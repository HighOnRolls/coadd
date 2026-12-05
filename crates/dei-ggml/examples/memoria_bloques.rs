// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! T2.18: reproduce la secuencia de carga del nodo (`trabajar` en dei-cli/src/nodo.rs) para medir
//! la memoria privada del proceso desde afuera: carga un bloque con mmap, abre una sesion, hace un
//! pedido de calentamiento y 5 pedidos de 1 paso, suelta sesion y modelo, y pasa al siguiente.
//!
//! Uso: memoria_bloques [--sin-repack] [--retener] [--tope-ram-gb N] [--prefetch auto|si|no] ruta[@u] [ruta[@u] ...]
//! (`@u` marca el bloque que contiene la ultima capa). Cada marca sale por stdout con `flush`.

#![allow(clippy::expect_used)] // ejemplo de medicion: falla fuerte, sin manejo de errores

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use dei_ggml::{EntradaBloque, Motor};

fn marca(texto: &str) {
    println!("{texto}");
    let _ = std::io::stdout().flush();
}

fn pausa() {
    std::thread::sleep(Duration::from_secs(6));
}

fn main() {
    let mut sin_repack = false;
    let mut retener = false;
    let mut tope: Option<f64> = None;
    let mut bloques: Vec<(PathBuf, bool)> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--sin-repack" => sin_repack = true,
            "--retener" => retener = true,
            "--prefetch" => {
                let modo = args.next().expect("valor").parse().expect("auto, si o no");
                dei_ggml::prefetch::fijar_modo(modo);
            }
            "--tope-ram-gb" => tope = Some(args.next().expect("valor").parse().expect("numero")),
            _ => match a.strip_suffix("@u") {
                Some(r) => bloques.push((PathBuf::from(r), true)),
                None => bloques.push((PathBuf::from(a), false)),
            },
        }
    }
    if let Some(gb) = tope {
        dei_ggml::tope_ram::aplicar(gb).expect("aplicar tope");
    }
    let motor = Motor::iniciar().expect("iniciar motor");
    motor.sin_repack(sin_repack);
    marca(&format!("INICIO sin_repack={sin_repack} retener={retener}"));
    pausa();
    // Con --retener los modelos viejos no se sueltan (para ver cuanto pesaria acumularlos).
    let mut retenidos = Vec::new();
    for (i, (ruta, es_ultimo)) in bloques.iter().enumerate() {
        marca(&format!("CARGAR {i} {}", ruta.display()));
        let t0 = std::time::Instant::now();
        let modelo = motor.cargar_modelo_con(ruta, false).expect("cargar");
        let n_embd = modelo.info().n_embd as usize;
        marca(&format!(
            "CARGADO {i} carga_ms={}",
            t0.elapsed().as_millis()
        ));
        pausa();
        {
            let mut ses = modelo
                .abrir_bloque_con(&motor, 2048, 6, *es_ultimo, None, None)
                .expect("abrir");
            marca(&format!("SESION_ABIERTA {i}"));
            let entrada: Vec<f32> = (0..8 * n_embd).map(|k| ((k % 97) as f32) * 0.001).collect();
            ses.avanzar(EntradaBloque::Oculto(&entrada), 0)
                .expect("calentar");
            marca(&format!("CALENTADO {i}"));
            pausa();
            let uno: Vec<f32> = (0..n_embd).map(|k| ((k % 89) as f32) * 0.001).collect();
            for p in 0..5u32 {
                ses.avanzar(EntradaBloque::Oculto(&uno), 8 + p)
                    .expect("paso");
            }
            marca(&format!("CINCO_PEDIDOS {i}"));
            pausa();
        }
        marca(&format!("SESION_SOLTADA {i}"));
        pausa();
        if retener {
            retenidos.push(modelo);
        } else {
            drop(modelo);
            marca(&format!("MODELO_SOLTADO {i}"));
            pausa();
        }
    }
    marca("FIN");
    pausa();
    drop(retenidos);
}
