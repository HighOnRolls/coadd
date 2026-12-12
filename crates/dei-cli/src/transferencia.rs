// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Transferencia de bloques por el protocolo (T1.11, PROTOCOLO 5.6): el coordinador sirve trozos
//! del archivo del bloque y el nodo los pide, reanuda si se cortó y verifica el sha256 al final.
//!
//! shortcut: la E/S de archivos es bloqueante dentro de las tareas async (trozos de 4 MiB);
//! cambiar a `spawn_blocking` si el nodo llega a atender muchas transferencias a la vez.

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use dei_red::Conexion;
use dei_red::mensajes::{ErrorMsg, Mensaje, PedirBloque, TrozoBloque};

/// Tamano de trozo que pide el nodo.
pub const TROZO: u32 = 4 << 20;
/// Lo maximo que el coordinador acepta servir por trozo.
const TROZO_MAX: u32 = 16 << 20;

pub fn error(codigo: &str, detalle: impl std::fmt::Display) -> ErrorMsg {
    ErrorMsg {
        codigo: codigo.into(),
        detalle: detalle.to_string(),
    }
}

/// Coordinador: contesta un `pedir_bloque` con el trozo pedido de `origen` (o con un `error`).
/// `sha256` es el de la asignacion; no se sirve un bloque distinto del asignado.
pub fn responder_pedido(origen: &Path, sha256: &str, p: &PedirBloque) -> Mensaje {
    if !p.sha256.eq_ignore_ascii_case(sha256) {
        return Mensaje::Error(error(
            "hash_distinto",
            format!("se pidio {} y el bloque asignado es {sha256}", p.sha256),
        ));
    }
    let leer = || -> std::io::Result<(u64, Vec<u8>)> {
        let mut f = std::fs::File::open(origen)?;
        let total = f.metadata()?.len();
        let n = u64::from(p.max.min(TROZO_MAX)).min(total.saturating_sub(p.desde));
        let mut datos = vec![0u8; usize::try_from(n).unwrap_or(0)];
        if n > 0 {
            f.seek(SeekFrom::Start(p.desde))?;
            f.read_exact(&mut datos)?;
        }
        Ok((total, datos))
    };
    match leer() {
        Ok((total, datos)) => Mensaje::TrozoBloque(TrozoBloque {
            sha256: sha256.to_string(),
            desde: p.desde,
            total,
            datos,
        }),
        Err(e) => Mensaje::Error(error(
            "sin_modelo",
            format!("no se pudo leer el bloque: {e}"),
        )),
    }
}

/// El nombre de archivo del bloque viene de la red: sin directorios ni `..`.
pub fn nombre_valido(id: &str) -> Result<&str, ErrorMsg> {
    let malo = id.is_empty()
        || id == "."
        || id == ".."
        || id.contains(['/', '\\', ':', '\0'])
        || id.ends_with('.');
    if malo {
        return Err(error(
            "interno",
            format!("nombre de bloque invalido: {id:?}"),
        ));
    }
    Ok(id)
}

fn con_sufijo(ruta: &Path, sufijo: &str) -> PathBuf {
    let mut o = ruta.as_os_str().to_owned();
    o.push(sufijo);
    PathBuf::from(o)
}

/// Nodo: deja en `carpeta/id` un archivo con el sha256 pedido, bajandolo de `c` si hace falta.
/// Reanuda desde `<id>.parcial`. Un archivo existente con otro sha256 pasa a `.viejo` (nunca se
/// borra). `trozo` es el tamano pedido por mensaje.
pub async fn obtener(
    c: &mut Conexion,
    carpeta: &Path,
    id: &str,
    sha256: &str,
    trozo: u32,
) -> Result<u64, ErrorMsg> {
    let interno = |e: &dyn std::fmt::Display| error("interno", e);
    let destino = carpeta.join(nombre_valido(id)?);
    std::fs::create_dir_all(carpeta).map_err(|e| interno(&e))?;
    if destino.exists() {
        let real = hash(&destino).await?;
        if real.eq_ignore_ascii_case(sha256) {
            dei_carga::registrar_verificado(&destino, &real);
            let bytes = std::fs::metadata(&destino).map_err(|e| interno(&e))?.len();
            return Ok(bytes);
        }
        let mut viejo = con_sufijo(&destino, ".viejo");
        for i in 1.. {
            if !viejo.exists() {
                break;
            }
            viejo = con_sufijo(&destino, &format!(".viejo.{i}"));
        }
        std::fs::rename(&destino, &viejo).map_err(|e| interno(&e))?;
        eprintln!(
            "aviso: {} tenia otro sha256 ({real}); quedo guardado como {}",
            destino.display(),
            viejo.display()
        );
    }
    let parcial = con_sufijo(&destino, ".parcial");
    let mut archivo = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&parcial)
        .map_err(|e| interno(&e))?;
    let mut desde = archivo.metadata().map_err(|e| interno(&e))?.len();
    if desde > 0 {
        eprintln!("reanudando {} desde el byte {desde}", parcial.display());
    }
    let inicio = Instant::now();
    let desde_inicial = desde;
    loop {
        c.enviar(Mensaje::PedirBloque(PedirBloque {
            sha256: sha256.to_string(),
            desde,
            max: trozo,
        }))
        .await
        .map_err(|e| interno(&e))?;
        let t = match c.recibir().await.map_err(|e| interno(&e))? {
            Some(Mensaje::TrozoBloque(t)) => t,
            Some(Mensaje::Error(e)) => return Err(e),
            otro => {
                return Err(interno(&format!(
                    "se esperaba trozo_bloque, llego {otro:?}"
                )));
            }
        };
        if t.desde != desde || !t.sha256.eq_ignore_ascii_case(sha256) {
            return Err(interno(&"trozo_bloque fuera de lugar"));
        }
        if desde > t.total {
            // El parcial es mas grande que el bloque: no sirve, se empieza de cero.
            drop(archivo);
            std::fs::remove_file(&parcial).map_err(|e| interno(&e))?;
            return Err(error(
                "interno",
                "el parcial no corresponde al bloque; reintentar",
            ));
        }
        archivo.write_all(&t.datos).map_err(|e| interno(&e))?;
        desde += t.datos.len() as u64;
        if desde == t.total {
            break;
        }
        if t.datos.is_empty() {
            return Err(interno(
                &"el coordinador mando un trozo vacio antes del final",
            ));
        }
    }
    archivo.sync_all().map_err(|e| interno(&e))?;
    drop(archivo);
    let real = hash(&parcial).await?;
    if !real.eq_ignore_ascii_case(sha256) {
        std::fs::remove_file(&parcial).map_err(|e| interno(&e))?;
        return Err(error(
            "hash_distinto",
            format!("el bloque recibido tiene sha256 {real} y se esperaba {sha256}"),
        ));
    }
    std::fs::rename(&parcial, &destino).map_err(|e| interno(&e))?;
    dei_carga::registrar_verificado(&destino, &real);
    let s = inicio.elapsed().as_secs_f64();
    let recibido = desde - desde_inicial;
    eprintln!(
        "bloque recibido: {recibido} bytes en {:.0} ms ({:.1} MB/s)",
        s * 1000.0,
        recibido as f64 / 1e6 / s.max(1e-9)
    );
    Ok(desde)
}

async fn hash(ruta: &Path) -> Result<String, ErrorMsg> {
    let r = ruta.to_path_buf();
    tokio::task::spawn_blocking(move || dei_carga::sha256_archivo(&r))
        .await
        .map_err(|e| error("interno", e))?
        .map_err(|e| error("interno", e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use dei_red::transporte::cargar_o_crear_clave;
    use dei_red::{PeerId, Red};
    use std::sync::{Arc, Mutex};

    fn contenido(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 31 % 251) as u8).collect()
    }

    fn sha(datos: &[u8]) -> String {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("x");
        std::fs::write(&r, datos).unwrap();
        dei_carga::sha256_archivo(&r).unwrap()
    }

    /// Dos extremos conectados: (cliente que baja, servidor que entrega, directorio de claves).
    async fn par() -> (
        Conexion,
        tokio::sync::mpsc::Receiver<(PeerId, Conexion)>,
        Arc<Red>,
    ) {
        let d = tempfile::tempdir().unwrap();
        let red = |f: &str| {
            Arc::new(Red::iniciar(cargar_o_crear_clave(&d.path().join(f)).unwrap(), false).unwrap())
        };
        let (a, b) = (red("a"), red("b"));
        let dir = a
            .escuchar("/ip4/127.0.0.1/tcp/0".parse().unwrap())
            .await
            .unwrap();
        let entrantes = a.aceptar().unwrap();
        let peer = b.conectar(dir).await.unwrap();
        let c = b.abrir(peer).await.unwrap();
        // `a` y `b` tienen que seguir vivas mientras dure la prueba.
        std::mem::forget(a);
        (c, entrantes, b)
    }

    /// Sirve trozos de `origen` hasta `cortar_tras` pedidos (None = todos) y anota los `desde`.
    fn servidor(
        mut s: Conexion,
        origen: PathBuf,
        sha256: String,
        cortar_tras: Option<usize>,
        pedidos: Arc<Mutex<Vec<u64>>>,
    ) {
        tokio::spawn(async move {
            let mut n = 0;
            // El primer mensaje del cliente (hola) solo sirve para que el stream llegue.
            while let Ok(Some(m)) = s.recibir().await {
                let Mensaje::PedirBloque(p) = m else { continue };
                if cortar_tras == Some(n) {
                    return; // se suelta el stream: el corte
                }
                n += 1;
                pedidos.lock().unwrap().push(p.desde);
                if s.enviar(responder_pedido(&origen, &sha256, &p))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        });
    }

    #[test]
    fn los_trozos_juntos_son_el_archivo_y_el_final_es_vacio() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(1000);
        let o = d.path().join("b.gguf");
        std::fs::write(&o, &datos).unwrap();
        let h = sha(&datos);
        let mut junto = Vec::new();
        let mut desde = 0;
        while desde < 1000 {
            let p = PedirBloque {
                sha256: h.clone(),
                desde,
                max: 300,
            };
            let Mensaje::TrozoBloque(t) = responder_pedido(&o, &h, &p) else {
                panic!()
            };
            assert_eq!(t.total, 1000);
            assert!(t.datos.len() <= 300);
            junto.extend_from_slice(&t.datos);
            desde += t.datos.len() as u64;
        }
        assert_eq!(junto, datos);
        let p = PedirBloque {
            sha256: h.clone(),
            desde: 1000,
            max: 300,
        };
        let Mensaje::TrozoBloque(t) = responder_pedido(&o, &h, &p) else {
            panic!()
        };
        assert!(t.datos.is_empty());
        let p = PedirBloque {
            sha256: "0".repeat(64),
            desde: 0,
            max: 10,
        };
        let Mensaje::Error(e) = responder_pedido(&o, &h, &p) else {
            panic!()
        };
        assert_eq!(e.codigo, "hash_distinto");
    }

    #[test]
    fn nombres_peligrosos_se_rechazan() {
        for n in ["", "..", "a/b", "a\\b", "C:x", "x."] {
            assert!(nombre_valido(n).is_err(), "{n:?}");
        }
        assert_eq!(
            nombre_valido("olmoe-0-7-sc.gguf").unwrap(),
            "olmoe-0-7-sc.gguf"
        );
    }

    #[tokio::test]
    async fn baja_el_bloque_en_trozos_y_lo_verifica() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(10_000);
        let o = d.path().join("origen.gguf");
        std::fs::write(&o, &datos).unwrap();
        let h = sha(&datos);
        let (mut c, mut ent, _red) = par().await;
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        c.enviar(Mensaje::Hola(dei_red::mensajes::Hola {
            implementacion: "x".into(),
            roles: vec![],
            ram_util_bytes: 0,
            perfil: None,
            modelos: vec![],
            latido_ms: 1,
        }))
        .await
        .unwrap();
        let (_, s) = ent.recv().await.unwrap();
        servidor(s, o, h.clone(), None, pedidos.clone());
        let carpeta = d.path().join("bloques");
        let r = obtener(&mut c, &carpeta, "b.gguf", &h, 4096).await.unwrap();
        assert_eq!(std::fs::read(carpeta.join("b.gguf")).unwrap(), datos);
        assert_eq!(r, 10_000);
        assert!(!carpeta.join("b.gguf.parcial").exists());
        assert_eq!(*pedidos.lock().unwrap(), vec![0, 4096, 8192]);
    }

    #[tokio::test]
    async fn si_se_corta_reanuda_desde_donde_quedo() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(10_000);
        let o = d.path().join("origen.gguf");
        std::fs::write(&o, &datos).unwrap();
        let h = sha(&datos);
        let carpeta = d.path().join("bloques");
        let hola = || {
            Mensaje::Hola(dei_red::mensajes::Hola {
                implementacion: "x".into(),
                roles: vec![],
                ram_util_bytes: 0,
                perfil: None,
                modelos: vec![],
                latido_ms: 1,
            })
        };
        // Primer intento: el servidor se cae despues de 2 trozos.
        let (mut c, mut ent, _r1) = par().await;
        c.enviar(hola()).await.unwrap();
        let (_, s) = ent.recv().await.unwrap();
        let p1 = Arc::new(Mutex::new(Vec::new()));
        servidor(s, o.clone(), h.clone(), Some(2), p1.clone());
        assert!(obtener(&mut c, &carpeta, "b.gguf", &h, 3000).await.is_err());
        assert_eq!(
            std::fs::metadata(carpeta.join("b.gguf.parcial"))
                .unwrap()
                .len(),
            6000
        );
        assert!(!carpeta.join("b.gguf").exists());
        // Segundo intento: arranca en 6000, no en 0.
        let (mut c, mut ent, _r2) = par().await;
        c.enviar(hola()).await.unwrap();
        let (_, s) = ent.recv().await.unwrap();
        let p2 = Arc::new(Mutex::new(Vec::new()));
        servidor(s, o, h.clone(), None, p2.clone());
        let r = obtener(&mut c, &carpeta, "b.gguf", &h, 3000).await.unwrap();
        assert_eq!(std::fs::read(carpeta.join("b.gguf")).unwrap(), datos);
        assert_eq!(r, 10_000);
        assert_eq!(*p1.lock().unwrap(), vec![0, 3000]);
        assert_eq!(*p2.lock().unwrap(), vec![6000, 9000]);
    }

    #[tokio::test]
    async fn sha256_alterado_se_rechaza_y_no_deja_el_archivo() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(5000);
        let o = d.path().join("origen.gguf");
        std::fs::write(&o, &datos).unwrap();
        // El coordinador cree que el bloque es otro: anuncia el sha de contenido distinto.
        let falso = sha(&contenido(4999));
        let carpeta = d.path().join("bloques");
        let (mut c, mut ent, _r) = par().await;
        c.enviar(Mensaje::Latido(dei_red::mensajes::Latido {
            carga: None,
            ram_libre_bytes: None,
        }))
        .await
        .unwrap();
        let (_, s) = ent.recv().await.unwrap();
        servidor(s, o, falso.clone(), None, Arc::new(Mutex::new(Vec::new())));
        let e = obtener(&mut c, &carpeta, "b.gguf", &falso, 2048)
            .await
            .err()
            .unwrap();
        assert_eq!(e.codigo, "hash_distinto");
        assert!(!carpeta.join("b.gguf").exists());
        assert!(!carpeta.join("b.gguf.parcial").exists());
    }

    #[tokio::test]
    async fn un_bloque_existente_con_otro_sha_pasa_a_viejo_y_no_se_borra() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(3000);
        let o = d.path().join("origen.gguf");
        std::fs::write(&o, &datos).unwrap();
        let h = sha(&datos);
        let carpeta = d.path().join("bloques");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("b.gguf"), b"del usuario").unwrap();
        std::fs::write(carpeta.join("b.gguf.viejo"), b"mas viejo").unwrap();
        let (mut c, mut ent, _r) = par().await;
        c.enviar(Mensaje::Latido(dei_red::mensajes::Latido {
            carga: None,
            ram_libre_bytes: None,
        }))
        .await
        .unwrap();
        let (_, s) = ent.recv().await.unwrap();
        servidor(s, o, h.clone(), None, Arc::new(Mutex::new(Vec::new())));
        obtener(&mut c, &carpeta, "b.gguf", &h, 2048).await.unwrap();
        assert_eq!(std::fs::read(carpeta.join("b.gguf")).unwrap(), datos);
        assert_eq!(
            std::fs::read(carpeta.join("b.gguf.viejo")).unwrap(),
            b"mas viejo"
        );
        assert_eq!(
            std::fs::read(carpeta.join("b.gguf.viejo.1")).unwrap(),
            b"del usuario"
        );
    }

    #[tokio::test]
    async fn un_bloque_que_ya_esta_bien_no_se_pide() {
        let d = tempfile::tempdir().unwrap();
        let datos = contenido(3000);
        let h = sha(&datos);
        let carpeta = d.path().join("bloques");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("b.gguf"), &datos).unwrap();
        let (mut c, _ent, _r) = par().await;
        // Nadie atiende: si pidiera algo, quedaria colgado.
        let r = obtener(&mut c, &carpeta, "b.gguf", &h, 2048).await.unwrap();
        assert_eq!(r, 3000);
    }
}
