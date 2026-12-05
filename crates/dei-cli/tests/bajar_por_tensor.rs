// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T3.10: manifiesto v2 de Qwen3-0.6B (`--por-tensor`, sin bloques) y `dei bloque bajar` de tres
//! rangos que ningun manifiesto v1 listaria (0-6 sin cabeza, 7-19 sin cabeza, 20-27): el archivo
//! bajado tiene el mismo sha256 que el corte local. Puerto 4150.
//! `DEI_MODELO_PLANTILLA=<Qwen3-0.6B-Q8_0.gguf> cargo test -p dei-cli --test bajar_por_tensor --
//! --ignored --nocapture` (debug; sin --release).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod comun;

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

use comun::texto_ruta;

const DEI: &str = env!("CARGO_BIN_EXE_dei");
const PUERTO_HTTP: u16 = 4150;

fn atender(mut s: TcpStream, archivo: &Path) -> std::io::Result<()> {
    let mut lector = BufReader::new(s.try_clone()?);
    loop {
        let mut rango = None;
        let mut linea = String::new();
        if lector.read_line(&mut linea)? == 0 {
            return Ok(());
        }
        loop {
            let mut h = String::new();
            lector.read_line(&mut h)?;
            if h.trim().is_empty() {
                break;
            }
            if let Some(r) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                let (a, b) = r.trim().split_once('-').unwrap();
                rango = Some((a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap()));
            }
        }
        let total = std::fs::metadata(archivo)?.len();
        let (a, b) = rango.map_or((0, total - 1), |(a, b)| (a, b.min(total - 1)));
        let mut f = std::fs::File::open(archivo)?;
        f.seek(SeekFrom::Start(a))?;
        let mut datos = vec![0u8; (b - a + 1) as usize];
        f.read_exact(&mut datos)?;
        write!(
            s,
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{total}\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
            datos.len()
        )?;
        s.write_all(&datos)?;
    }
}

fn dei(args: &[&str]) -> String {
    let o = Command::new(DEI).args(args).output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "dei {args:?}: {err}");
    format!("{}{err}", String::from_utf8_lossy(&o.stdout))
}

#[test]
#[ignore = "necesita Qwen3-0.6B en DEI_MODELO_PLANTILLA"]
fn tres_rangos_fuera_de_manifiesto_dan_el_mismo_sha_que_el_corte_local() {
    let modelo: PathBuf = std::env::var("DEI_MODELO_PLANTILLA")
        .expect("falta DEI_MODELO_PLANTILLA")
        .into();
    let base = std::env::temp_dir().join(format!("dei-t310-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let l = TcpListener::bind(("127.0.0.1", PUERTO_HTTP)).unwrap();
    let archivo = modelo.clone();
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let a = archivo.clone();
            std::thread::spawn(move || {
                let _ = atender(s, &a);
            });
        }
    });

    let man = base.join("manifiesto.toml");
    let (m, mt) = (texto_ruta(&modelo), texto_ruta(&man));
    dei(&[
        "bloque",
        "manifiesto",
        "--modelo",
        &m,
        "--por-tensor",
        "--salida",
        &mt,
    ]);
    let url = format!("http://127.0.0.1:{PUERTO_HTTP}/modelo.gguf");
    for (desde, hasta, sc) in [(0, 6, true), (7, 19, true), (20, 27, false)] {
        let (d, h) = (desde.to_string(), hasta.to_string());
        let baj = base.join(format!("baj-{desde}-{hasta}.gguf"));
        let loc = base.join(format!("loc-{desde}-{hasta}.gguf"));
        let (bt, lt) = (texto_ruta(&baj), texto_ruta(&loc));
        let mut a_bajar = vec![
            "bloque",
            "bajar",
            "--url",
            &url,
            "--desde",
            &d,
            "--hasta",
            &h,
            "--manifiesto",
            &mt,
            "--salida",
            &bt,
        ];
        let mut a_cortar = vec![
            "bloque", "cortar", "--modelo", &m, "--desde", &d, "--hasta", &h, "--salida", &lt,
        ];
        if sc {
            a_bajar.push("--sin-cabeza");
            a_cortar.push("--sin-cabeza");
        }
        let salida = dei(&a_bajar);
        dei(&a_cortar);
        let (sb, sl) = (
            dei_carga::sha256_archivo(&baj).unwrap(),
            dei_carga::sha256_archivo(&loc).unwrap(),
        );
        eprintln!("{desde}-{hasta}: bajado {sb} / local {sl}\n{salida}");
        assert_eq!(sb, sl, "{desde}-{hasta}");
        assert!(salida.contains(&sb), "no informa el sha256 del bloque");
        let _ = std::fs::remove_file(&baj);
        let _ = std::fs::remove_file(&loc);
    }
    let _ = std::fs::remove_dir_all(&base);
}
