// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei bloque bajar`: baja por rangos HTTP solo la cabecera y los tensores de un bloque, lo corta
//! con `cortar_bloque` y lo verifica contra el sha256 del manifiesto (T3.2). Con un manifiesto v2
//! (T3.10) verifica la cabecera y cada tensor bajado, asi que vale cualquier rango de capas.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use dei_ggml::{archivo_disperso, cortar_bloque, rangos_bloque};

use crate::manifiesto::Manifiesto;
use dei_ggml::RangosBloque;

/// Tamano maximo de un pedido: acota la memoria (por 4 en paralelo) y lo que se rebaja al reintentar.
const TROZO: u64 = if cfg!(test) { 1024 } else { 16 << 20 };
const PARALELO: usize = 4;
const INTENTOS: u32 = 5;
/// Primer pedido de cabecera; se duplica hasta poder leer la info de tensores.
const CABECERA_INICIAL: u64 = if cfg!(test) { 128 } else { 1 << 20 };
const CABECERA_MAXIMA: u64 = 256 << 20;

/// Lo que se bajo, para el reporte.
#[derive(Debug, Default, PartialEq)]
pub struct Resumen {
    pub bytes_bajados: u64,
    pub pedidos: u64,
    pub bytes_bloque: u64,
    pub bytes_modelo: u64,
    /// sha256 del archivo del bloque ya cortado.
    pub sha256_bloque: String,
}

/// Un pedido por rango: devuelve exactamente `[inicio, inicio + largo)` y el tamano total del
/// archivo. Solo acepta 206: si el servidor contesta otra cosa no se baja nada mas.
pub fn pedir(
    agente: &ureq::Agent,
    url: &str,
    inicio: u64,
    largo: u64,
) -> Result<(Vec<u8>, u64), String> {
    let fin = inicio + largo - 1;
    let r = agente
        .get(url)
        .header("Range", format!("bytes={inicio}-{fin}"))
        .call()
        .map_err(|e| format!("{url}: {e}"))?;
    match r.status().as_u16() {
        206 => {}
        // No se lee el cuerpo: es el archivo entero.
        200 => {
            return Err("el servidor contesto 200 a un pedido por rango (se esperaba 206); no se baja el archivo entero".into());
        }
        otro => return Err(format!("el servidor contesto {otro}")),
    }
    let total = r
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            let (rango, total) = v.strip_prefix("bytes ")?.split_once('/')?;
            let (a, _) = rango.split_once('-')?;
            (a.parse::<u64>().ok()? == inicio).then_some(total.parse::<u64>().ok()?)
        })
        .ok_or("Content-Range ausente o que no empieza donde se pidio")?;
    let esperado = largo.min(total.saturating_sub(inicio));
    let mut datos = Vec::with_capacity(usize::try_from(esperado).map_err(|e| e.to_string())?);
    r.into_body()
        .into_reader()
        .take(esperado + 1)
        .read_to_end(&mut datos)
        .map_err(|e| e.to_string())?;
    if datos.len() as u64 != esperado {
        return Err(format!(
            "llegaron {} bytes y se esperaban {esperado}",
            datos.len()
        ));
    }
    Ok((datos, total))
}

/// Reintenta con espera creciente (1, 2, 4, 8 s).
fn pedir_con_reintentos(
    agente: &ureq::Agent,
    url: &str,
    inicio: u64,
    largo: u64,
    pedidos: &AtomicU64,
) -> Result<(Vec<u8>, u64), String> {
    let mut espera = Duration::from_millis(if cfg!(test) { 1 } else { 1000 });
    for intento in 1..=INTENTOS {
        pedidos.fetch_add(1, Ordering::Relaxed);
        match pedir(agente, url, inicio, largo) {
            Ok(r) => return Ok(r),
            // Un servidor sin Range no se arregla reintentando.
            Err(e) if intento == INTENTOS || e.contains("se esperaba 206") => return Err(e),
            Err(e) => {
                eprintln!("bytes {inicio}+{largo}: {e}; reintento {intento}/{INTENTOS}");
                std::thread::sleep(espera);
                espera *= 2;
            }
        }
    }
    Err("sin intentos".into())
}

#[cfg(windows)]
fn escribir_en(f: &File, datos: &[u8], pos: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut hecho = 0;
    while hecho < datos.len() {
        hecho += f.seek_write(&datos[hecho..], pos + hecho as u64)?;
    }
    Ok(())
}

#[cfg(unix)]
fn escribir_en(f: &File, datos: &[u8], pos: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, datos, pos)
}

/// Junta rangos contiguos y los parte en trozos de a lo sumo `TROZO` bytes. `rangos` viene ordenado.
fn trozos(rangos: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut juntos: Vec<(u64, u64)> = Vec::new();
    for &(inicio, largo) in rangos.iter().filter(|r| r.1 > 0) {
        match juntos.last_mut() {
            Some(u) if u.0 + u.1 >= inicio => u.1 = u.1.max(inicio + largo - u.0),
            _ => juntos.push((inicio, largo)),
        }
    }
    let mut salida = Vec::new();
    for (inicio, largo) in juntos {
        let mut pos = 0;
        while pos < largo {
            let n = TROZO.min(largo - pos);
            salida.push((inicio + pos, n));
            pos += n;
        }
    }
    salida
}

/// Pide prefijos cada vez mas grandes hasta poder leer la cabecera del GGUF. Deja el prefijo en
/// `prefijo` y devuelve el tamano total del archivo, cuantos bytes se bajaron y los rangos del bloque.
fn bajar_cabecera(
    agente: &ureq::Agent,
    url: &str,
    prefijo: &Path,
    bloque: (u32, u32, bool),
    (pedidos, bajados): (&AtomicU64, &AtomicU64),
) -> Result<(u64, Vec<u8>, dei_ggml::RangosBloque), String> {
    let mut largo = CABECERA_INICIAL;
    loop {
        let (datos, total) = pedir_con_reintentos(agente, url, 0, largo, pedidos)?;
        // Cuenta cada intento, tambien los prefijos que no alcanzaron.
        bajados.fetch_add(datos.len() as u64, Ordering::Relaxed);
        std::fs::write(prefijo, &datos).map_err(|e| format!("{}: {e}", prefijo.display()))?;
        let completo = datos.len() as u64 >= total;
        match rangos_bloque(prefijo, bloque.0, bloque.1, bloque.2) {
            Ok(r) if r.inicio_datos <= datos.len() as u64 => return Ok((total, datos, r)),
            // El relleno de alineacion de despues de la info de tensores cae fuera del prefijo.
            Ok(r) if r.inicio_datos <= CABECERA_MAXIMA => largo = r.inicio_datos,
            // Un error de rango o de arquitectura no se arregla con mas bytes.
            Err(e) if completo || largo >= CABECERA_MAXIMA || !e.to_string().contains("GGUF") => {
                return Err(e.to_string());
            }
            _ => largo = (largo * 2).min(CABECERA_MAXIMA),
        }
    }
}

fn leer_progreso(ruta: &Path) -> std::collections::HashSet<(u64, u64)> {
    std::fs::read_to_string(ruta)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (a, b) = l.split_once(',')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .collect()
}

/// Verifica contra el manifiesto v2 cada tensor del bloque ya bajado en `disperso`. Los tensores
/// que `sin_cabeza` recorta a una fila (`token_embd`, `output`) no se bajan enteros y no se
/// pueden verificar: el bloque nunca lee esa fila (T3.10, decision).
fn verificar_tensores(
    man: &Manifiesto,
    disperso: &Path,
    rangos: &RangosBloque,
) -> Result<(), String> {
    for &(offset, bytes) in &rangos.rangos {
        let t = man
            .tensores
            .binary_search_by_key(&offset, |t| t.offset)
            .map(|i| &man.tensores[i])
            .map_err(|_| format!("el tensor en el offset {offset} no esta en el manifiesto"))?;
        if bytes != t.bytes {
            continue;
        }
        let real = dei_carga::sha256_rango(disperso, offset, bytes).map_err(|e| e.to_string())?;
        if !real.eq_ignore_ascii_case(&t.sha256) {
            return Err(format!(
                "el tensor {} (offset {offset}, {bytes} bytes) no coincide con el manifiesto (sha256 {real}, esperado {}): el servidor sirve otro contenido; no se corta el bloque",
                t.nombre, t.sha256
            ));
        }
    }
    Ok(())
}

pub fn bajar(
    url: &str,
    (desde, hasta, sin_cabeza): (u32, u32, bool),
    ruta_manifiesto: &Path,
    salida: &Path,
) -> Result<Resumen, String> {
    let texto = std::fs::read_to_string(ruta_manifiesto)
        .map_err(|e| format!("{}: {e}", ruta_manifiesto.display()))?;
    let manifiesto = Manifiesto::desde_texto(&texto)?;
    let entrada = manifiesto
        .bloques
        .iter()
        .find(|b| b.desde == desde && b.hasta == hasta && b.sin_cabeza == sin_cabeza);
    // Un v1 solo sabe verificar los bloques que lista; un v2 verifica por tensor.
    if entrada.is_none() && !manifiesto.es_v2() {
        return Err(format!(
            "el manifiesto no tiene el bloque {desde}..={hasta}{} (es v1: regenerarlo con --por-tensor para bajar cualquier rango)",
            if sin_cabeza { " sin cabeza" } else { "" }
        ));
    }
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into();
    let (pedidos, bajados) = (AtomicU64::new(0), AtomicU64::new(0));
    let inicio = Instant::now();

    let parcial = PathBuf::from(format!("{}.parcial", salida.display()));
    std::fs::create_dir_all(&parcial).map_err(|e| format!("{}: {e}", parcial.display()))?;
    let (disperso, prefijo, ruta_progreso) = (
        parcial.join("disperso.gguf"),
        parcial.join("prefijo.bin"),
        parcial.join("progreso.txt"),
    );

    // El prefijo se pide siempre (es chico): da el tamano total y los rangos sin guardar estado.
    let (total, cabecera, rangos) = bajar_cabecera(
        &agente,
        url,
        &prefijo,
        (desde, hasta, sin_cabeza),
        (&pedidos, &bajados),
    )?;
    if total != manifiesto.modelo.bytes {
        return Err(format!(
            "el archivo de la URL pesa {total} bytes y el manifiesto dice {} ({}): no es el mismo modelo",
            manifiesto.modelo.bytes, manifiesto.modelo.nombre
        ));
    }
    let mut cab = cabecera;
    cab.truncate(usize::try_from(rangos.inicio_datos).map_err(|e| e.to_string())?);
    if let Some(c) = &manifiesto.cabecera {
        let sha = dei_carga::sha256_bytes(&cab);
        if rangos.inicio_datos != c.bytes || !sha.eq_ignore_ascii_case(&c.sha256) {
            let _ = std::fs::remove_dir_all(&parcial);
            return Err(format!(
                "la cabecera del GGUF bajado ({} bytes, sha256 {sha}) no coincide con el manifiesto ({} bytes, {}): no es el mismo modelo",
                rangos.inicio_datos, c.bytes, c.sha256
            ));
        }
    }
    let archivo = archivo_disperso(&disperso, total).map_err(|e| e.to_string())?;
    escribir_en(&archivo, &cab, 0).map_err(|e| e.to_string())?;

    let hechos = leer_progreso(&ruta_progreso);
    let pendientes: Vec<(u64, u64)> = trozos(&rangos.rangos)
        .into_iter()
        .filter(|t| !hechos.contains(t))
        .collect();
    let progreso = Mutex::new(
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&ruta_progreso)
            .map_err(|e| e.to_string())?,
    );
    let (siguiente, error) = (AtomicUsize::new(0), Mutex::new(None::<String>));
    std::thread::scope(|s| {
        for _ in 0..PARALELO.min(pendientes.len()) {
            s.spawn(|| {
                loop {
                    let i = siguiente.fetch_add(1, Ordering::Relaxed);
                    let Some(&(pos, largo)) = pendientes.get(i) else {
                        return;
                    };
                    if error
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .is_some()
                    {
                        return;
                    }
                    let r = pedir_con_reintentos(&agente, url, pos, largo, &pedidos).and_then(
                        |(datos, _)| {
                            escribir_en(&archivo, &datos, pos).map_err(|e| e.to_string())?;
                            bajados.fetch_add(datos.len() as u64, Ordering::Relaxed);
                            let mut p = progreso.lock().unwrap_or_else(PoisonError::into_inner);
                            writeln!(p, "{pos},{largo}").map_err(|e| e.to_string())
                        },
                    );
                    if let Err(e) = r {
                        error
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .get_or_insert(e);
                        return;
                    }
                }
            });
        }
    });
    if let Some(e) = error.into_inner().unwrap_or_else(PoisonError::into_inner) {
        // Se conserva `.parcial`: volver a correr sigue donde quedo.
        return Err(e);
    }
    drop(archivo);
    if manifiesto.es_v2()
        && let Err(e) = verificar_tensores(&manifiesto, &disperso, &rangos)
    {
        // El contenido ya no es de fiar: no se corta nada ni se reanuda.
        let _ = std::fs::remove_dir_all(&parcial);
        return Err(e);
    }

    let tmp = PathBuf::from(format!("{}.cortando", salida.display()));
    let verificado = cortar_bloque(&disperso, desde, hasta, &tmp, sin_cabeza)
        .map_err(|e| e.to_string())
        .and_then(|inf| {
            let sha = dei_carga::sha256_archivo(&tmp).map_err(|e| e.to_string())?;
            // Si el manifiesto lista este corte tambien se compara el bloque entero (red de
            // seguridad extra); si no, los tensores ya verificados garantizan el contenido.
            match entrada {
                Some(e) if !(sha.eq_ignore_ascii_case(&e.sha256) && inf.bytes_archivo == e.bytes) => {
                    Err(format!(
                        "el bloque bajado no coincide con el manifiesto (sha256 {sha}, esperado {}): se descarta; borre {} para empezar de cero",
                        e.sha256,
                        parcial.display()
                    ))
                }
                _ => Ok((sha, inf.bytes_archivo)),
            }
        });
    let sha256_bloque;
    let bytes_bloque;
    match verificado {
        Ok((sha, bytes)) => {
            (sha256_bloque, bytes_bloque) = (sha, bytes);
            std::fs::rename(&tmp, salida).map_err(|e| format!("{}: {e}", salida.display()))?;
            let _ = std::fs::remove_dir_all(&parcial);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            // Un resultado malo no se reanuda: el progreso ya no es de fiar.
            let _ = std::fs::remove_dir_all(&parcial);
            return Err(e);
        }
    }
    let r = Resumen {
        bytes_bajados: bajados.load(Ordering::Relaxed),
        pedidos: pedidos.load(Ordering::Relaxed),
        bytes_bloque,
        bytes_modelo: total,
        sha256_bloque,
    };
    println!(
        "{}: bloque {desde}..={hasta} verificado{}; sha256 {}; bajados {:.1} MB en {} pedidos y {:.1} s (bloque {:.1} MB, modelo entero {:.1} MB)",
        salida.display(),
        if manifiesto.es_v2() {
            " por tensor"
        } else {
            ""
        },
        r.sha256_bloque,
        r.bytes_bajados as f64 / 1e6,
        r.pedidos,
        inicio.elapsed().as_secs_f64(),
        r.bytes_bloque as f64 / 1e6,
        r.bytes_modelo as f64 / 1e6,
    );
    Ok(r)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use crate::manifiesto::{BloqueManifiesto, ModeloOrigen};
    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use std::sync::Arc;

    #[test]
    fn trozos_junta_contiguos_y_parte() {
        let t = trozos(&[(0, 10), (10, 5), (100, TROZO + 1), (0, 0)]);
        assert_eq!(t, vec![(0, 15), (100, TROZO), (100 + TROZO, 1)]);
    }

    fn texto(v: &mut Vec<u8>, t: &str) {
        v.extend((t.len() as u64).to_le_bytes());
        v.extend(t.as_bytes());
    }

    /// GGUF v3 de 6 capas, F32, escrito a mano (alineacion 32, con tokenizador de 2 tokens).
    pub(crate) fn gguf_chico() -> Vec<u8> {
        let mut tensores: Vec<(String, Vec<u64>)> = vec![
            ("token_embd.weight".into(), vec![8, 16]),
            ("output_norm.weight".into(), vec![8]),
            ("output.weight".into(), vec![8, 16]),
        ];
        for i in 0..6 {
            tensores.push((format!("blk.{i}.attn_norm.weight"), vec![8]));
            tensores.push((format!("blk.{i}.ffn_up.weight"), vec![8, 64]));
        }
        let mut v = b"GGUF".to_vec();
        v.extend(3u32.to_le_bytes());
        v.extend((tensores.len() as u64).to_le_bytes());
        v.extend(3u64.to_le_bytes());
        texto(&mut v, "tokenizer.ggml.tokens");
        v.extend(9u32.to_le_bytes());
        v.extend(8u32.to_le_bytes());
        v.extend(2u64.to_le_bytes());
        texto(&mut v, "a");
        texto(&mut v, "b");
        texto(&mut v, "general.architecture");
        v.extend(8u32.to_le_bytes());
        texto(&mut v, "llama");
        texto(&mut v, "llama.block_count");
        v.extend(4u32.to_le_bytes());
        v.extend(6u32.to_le_bytes());
        let mut offset = 0u64;
        let mut datos = Vec::new();
        for (n, (nombre, dims)) in tensores.iter().enumerate() {
            let bytes = dims.iter().product::<u64>() * 4;
            texto(&mut v, nombre);
            v.extend((dims.len() as u32).to_le_bytes());
            for d in dims {
                v.extend(d.to_le_bytes());
            }
            v.extend(0u32.to_le_bytes());
            v.extend(offset.to_le_bytes());
            datos.extend((0..bytes).map(|i| (i as u8).wrapping_mul(31).wrapping_add(n as u8)));
            let pad = bytes.next_multiple_of(32) - bytes;
            datos.extend((0..pad).map(|_| 0u8));
            offset += bytes.next_multiple_of(32);
        }
        v.resize(v.len().next_multiple_of(32), 0);
        v.extend(datos);
        v
    }

    #[derive(Clone)]
    struct Estado {
        datos: Arc<Vec<u8>>,
        con_rango: bool,
        /// Desde el pedido N (contando desde 0) contesta 500.
        fallar_desde: usize,
        pedidos: Arc<std::sync::atomic::AtomicUsize>,
    }

    async fn servir(State(e): State<Estado>, h: HeaderMap) -> Response {
        let total = e.datos.len();
        if e.pedidos.fetch_add(1, Ordering::SeqCst) >= e.fallar_desde {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let rango = h
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split_once('-'))
            .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
        match rango {
            Some((a, b)) if e.con_rango && a < total => {
                let b = b.min(total - 1);
                (
                    StatusCode::PARTIAL_CONTENT,
                    [(header::CONTENT_RANGE, format!("bytes {a}-{b}/{total}"))],
                    e.datos[a..=b].to_vec(),
                )
                    .into_response()
            }
            _ => e.datos.to_vec().into_response(),
        }
    }

    /// Servidor local; devuelve la URL.
    pub(crate) fn servidor(datos: Vec<u8>, con_rango: bool, fallar_desde: usize) -> String {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                    tx.send(l.local_addr().unwrap()).unwrap();
                    let app = axum::Router::new()
                        .route("/m.gguf", axum::routing::get(servir))
                        .with_state(Estado {
                            datos: Arc::new(datos),
                            con_rango,
                            fallar_desde,
                            pedidos: Arc::default(),
                        });
                    axum::serve(l, app).await.unwrap();
                });
        });
        format!("http://{}/m.gguf", rx.recv().unwrap())
    }

    /// Manifiesto de la particion `cortes` (cubre las 6 capas); deja el corte local `elegido` en `c.gguf`.
    fn preparar(
        nombre: &str,
        cortes: &[(u32, u32, bool)],
        elegido: usize,
    ) -> (PathBuf, Vec<u8>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("dei-t32-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let datos = gguf_chico();
        let local = dir.join("local.gguf");
        std::fs::write(&local, &datos).unwrap();
        let bloques = cortes
            .iter()
            .enumerate()
            .map(|(i, &(desde, hasta, sin_cabeza))| {
                let c = dir.join(if i == elegido { "c.gguf" } else { "otro.gguf" });
                let inf = cortar_bloque(&local, desde, hasta, &c, sin_cabeza).unwrap();
                BloqueManifiesto {
                    archivo: "x".into(),
                    desde,
                    hasta,
                    sin_cabeza,
                    bytes: inf.bytes_archivo,
                    sha256: dei_carga::sha256_archivo(&c).unwrap(),
                }
            })
            .collect();
        let m = Manifiesto {
            modelo: ModeloOrigen {
                nombre: "local.gguf".into(),
                sha256: "a".repeat(64),
                bytes: datos.len() as u64,
            },
            bloques,
            cabecera: None,
            tensores: Vec::new(),
        };
        let ruta = dir.join("m.toml");
        std::fs::write(&ruta, toml::to_string_pretty(&m).unwrap()).unwrap();
        (dir, datos, ruta)
    }

    /// Manifiesto v2 (sin bloques) del GGUF chico, escrito junto a `local.gguf`.
    fn preparar_v2(nombre: &str) -> (PathBuf, Vec<u8>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("dei-t310-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let datos = gguf_chico();
        let local = dir.join("local.gguf");
        std::fs::write(&local, &datos).unwrap();
        let lista = dei_ggml::listar_tensores(&local).unwrap();
        let mut rangos = vec![(0, lista.inicio_datos)];
        rangos.extend(lista.tensores.iter().map(|t| (t.offset, t.bytes)));
        let (sha, mut shas) = dei_carga::sha256_archivo_y_rangos(&local, &rangos, |_| {}).unwrap();
        let m = Manifiesto {
            modelo: ModeloOrigen {
                nombre: "local.gguf".into(),
                sha256: sha,
                bytes: datos.len() as u64,
            },
            bloques: Vec::new(),
            cabecera: Some(crate::manifiesto::CabeceraManifiesto {
                bytes: lista.inicio_datos,
                sha256: shas.remove(0),
            }),
            tensores: lista
                .tensores
                .iter()
                .zip(shas)
                .map(|(t, sha256)| crate::manifiesto::TensorManifiesto {
                    capa: dei_ggml::capa_del_tensor(&t.nombre),
                    nombre: t.nombre.clone(),
                    offset: t.offset,
                    bytes: t.bytes,
                    sha256,
                })
                .collect(),
        };
        let ruta = dir.join("m.toml");
        std::fs::write(&ruta, toml::to_string_pretty(&m).unwrap()).unwrap();
        (dir, datos, ruta)
    }

    #[test]
    fn v2_baja_cualquier_rango_con_el_mismo_sha_que_el_corte_local() {
        let (dir, datos, man) = preparar_v2("rangos");
        let url = servidor(datos.clone(), true, usize::MAX);
        let local = dir.join("local.gguf");
        for (i, corte) in [(0, 1, true), (2, 3, false), (1, 4, true), (4, 5, false)]
            .into_iter()
            .enumerate()
        {
            let salida = dir.join(format!("b{i}.gguf"));
            let r = bajar(&url, corte, &man, &salida).unwrap();
            let esperado = dir.join(format!("e{i}.gguf"));
            cortar_bloque(&local, corte.0, corte.1, &esperado, corte.2).unwrap();
            let sha = dei_carga::sha256_archivo(&esperado).unwrap();
            assert_eq!(
                dei_carga::sha256_archivo(&salida).unwrap(),
                sha,
                "{corte:?}"
            );
            assert_eq!(r.sha256_bloque, sha, "{corte:?}");
            assert!(!dir.join(format!("b{i}.gguf.parcial")).exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v2_con_un_tensor_alterado_falla_en_ese_tensor_y_no_deja_bloque() {
        let (dir, mut datos, man) = preparar_v2("alterado");
        let t = Manifiesto::desde_texto(&std::fs::read_to_string(&man).unwrap()).unwrap();
        let t = t
            .tensores
            .iter()
            .find(|t| t.nombre == "blk.3.ffn_up.weight")
            .unwrap();
        datos[t.offset as usize + 5] ^= 0xff;
        let url = servidor(datos, true, usize::MAX);
        let salida = dir.join("bloque.gguf");
        let e = bajar(&url, (2, 3, false), &man, &salida).unwrap_err();
        assert!(
            e.contains("blk.3.ffn_up.weight") && e.contains("no coincide"),
            "{e}"
        );
        assert!(!salida.exists() && !dir.join("bloque.gguf.cortando").exists());
        assert!(!dir.join("bloque.gguf.parcial").exists());
        // Un tensor alterado fuera del rango pedido no molesta.
        let (dir2, mut datos2, man2) = preparar_v2("fuera");
        datos2[t.offset as usize + 5] ^= 0xff;
        let url2 = servidor(datos2, true, usize::MAX);
        bajar(&url2, (0, 1, true), &man2, &dir2.join("b.gguf")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn v1_rechaza_un_rango_fuera_del_manifiesto() {
        let (dir, datos, man) = preparar("v1", &[(0, 1, false), (2, 3, false), (4, 5, false)], 1);
        let url = servidor(datos, true, usize::MAX);
        let e = bajar(&url, (1, 4, true), &man, &dir.join("b.gguf")).unwrap_err();
        assert!(e.contains("es v1") && e.contains("--por-tensor"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_bloque_bajado_por_rangos_coincide_con_el_corte_local() {
        let particiones = [
            ([(0, 1, true), (2, 3, false), (4, 5, false)], 1),
            ([(0, 1, false), (2, 3, true), (4, 5, false)], 1),
            ([(0, 1, false), (2, 3, false), (4, 5, false)], 2),
            ([(0, 1, true), (2, 3, false), (4, 5, false)], 0),
        ];
        for (part, i) in particiones {
            let corte = part[i];
            let (dir, datos, man) = preparar("ok", &part, i);
            let url = servidor(datos.clone(), true, usize::MAX);
            let salida = dir.join("bloque.gguf");
            let r = bajar(&url, corte, &man, &salida).unwrap();
            let local = dir.join("c.gguf");
            assert_eq!(
                dei_carga::sha256_archivo(&salida).unwrap(),
                dei_carga::sha256_archivo(&local).unwrap(),
                "{corte:?}"
            );
            assert!(r.bytes_bajados < datos.len() as u64, "{corte:?}: {r:?}");
            assert!(!dir.join("bloque.gguf.parcial").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn sin_rango_no_baja_el_archivo_entero() {
        let (dir, datos, man) = preparar("sin", &[(0, 1, false), (2, 3, false), (4, 5, false)], 1);
        let url = servidor(datos, false, usize::MAX);
        let salida = dir.join("bloque.gguf");
        let e = bajar(&url, (2, 3, false), &man, &salida).unwrap_err();
        assert!(e.contains("206"), "{e}");
        assert!(!salida.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_sha_distinto_no_deja_el_bloque() {
        let (dir, datos, man) = preparar("mal", &[(0, 1, false), (2, 3, false), (4, 5, false)], 1);
        let t = std::fs::read_to_string(&man).unwrap();
        let mut m = Manifiesto::desde_texto(&t).unwrap();
        m.bloques[1].sha256 = "0".repeat(64);
        std::fs::write(&man, toml::to_string_pretty(&m).unwrap()).unwrap();
        let url = servidor(datos, true, usize::MAX);
        let salida = dir.join("bloque.gguf");
        let e = bajar(&url, (2, 3, false), &man, &salida).unwrap_err();
        assert!(e.contains("no coincide"), "{e}");
        assert!(!salida.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reanuda_sin_volver_a_bajar_lo_hecho() {
        let (dir, datos, man) = preparar("rea", &[(0, 1, false), (2, 3, false), (4, 5, false)], 1);
        let salida = dir.join("bloque.gguf");
        let completo = bajar(
            &servidor(datos.clone(), true, usize::MAX),
            (2, 3, false),
            &man,
            &salida,
        )
        .unwrap();
        std::fs::remove_file(&salida).unwrap();
        // Corrida que se cae despues de unos pedidos: deja `.parcial` con lo hecho.
        let e = bajar(
            &servidor(datos.clone(), true, 6),
            (2, 3, false),
            &man,
            &salida,
        )
        .unwrap_err();
        assert!(e.contains("500"), "{e}");
        assert!(
            dir.join("bloque.gguf.parcial")
                .join("progreso.txt")
                .exists()
        );
        let r = bajar(
            &servidor(datos, true, usize::MAX),
            (2, 3, false),
            &man,
            &salida,
        )
        .unwrap();
        assert!(
            r.bytes_bajados < completo.bytes_bajados,
            "{r:?} contra {completo:?}"
        );
        assert_eq!(
            dei_carga::sha256_archivo(&salida).unwrap(),
            dei_carga::sha256_archivo(&dir.join("c.gguf")).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
