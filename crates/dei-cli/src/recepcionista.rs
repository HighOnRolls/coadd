// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K4: la recepcionista, un modelo chico (Qwen3-0.6B Q8_0) que corre local en cada PC. Se baja
//! primero (con tamano y sha256 fijados), atiende un chat local sin red y resume en segundo plano
//! las conversaciones con la red.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use dei_ggml::OpcionesGeneracion;

use crate::conversaciones::{Almacen, Turno, estimar_tokens, ultimos_que_entran};

pub const URL: &str =
    "https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/resolve/main/Qwen3-0.6B-Q8_0.gguf";
pub const NOMBRE: &str = "Qwen3-0.6B-Q8_0.gguf";
pub const TAMANO: u64 = 639_446_688;
pub const SHA256: &str = "9465e63a22add5354d9bb4b99e90117043c7124007664907259bd16d043bb031";
/// Pruebas: usa este GGUF tal cual (sin bajar ni verificar).
const ENV_RUTA: &str = "DEI_RECEPCIONISTA_RUTA";

/// Prompt de sistema del chat local (incluido en el binario).
pub const PROMPT: &str = include_str!("recepcionista_prompt.md");
/// Primer mensaje de la recepcionista en el chat local.
pub const PRESENTACION: &str = "¡Hola! Soy la recepcionista de Coadd. Corro en tu propia PC, \
sin internet, y estoy para explicarte cómo funciona esto. Coadd junta computadoras comunes para \
correr entre todas un modelo de IA grande: cada una guarda y calcula un pedacito. Cuando el \
modelo grande termine de bajar vas a poder usarlo desde esta página; mientras tanto, preguntame \
lo que quieras.";

const CONTEXTO: u32 = 4096;
const HILOS: u32 = 2;
const MAX_TOKENS_CHAT: u32 = 400;
const MAX_TOKENS_RESUMEN: u32 = 300;
/// Tokens estimados hasta los que se resume la conversacion entera en vez de incrementalmente.
const PRESUPUESTO_RESUMEN_ENTERO: usize = 2400;
/// Caracteres de cada mensaje que entran en el pedido de resumen.
const MAX_CARACTERES_RESUMEN: usize = 1500;

#[derive(Debug, Clone, PartialEq)]
pub enum Fase {
    Pendiente,
    Bajando,
    Lista,
    Fallo(String),
}

/// Lo que devuelve el modelo.
#[derive(Debug, Clone)]
pub struct Salida {
    pub texto: String,
    pub tokens: usize,
    pub ms_prompt: f64,
    pub ms_generacion: f64,
}

impl Salida {
    pub fn tok_s(&self) -> f64 {
        if self.ms_generacion > 0.0 {
            self.tokens as f64 / (self.ms_generacion / 1000.0)
        } else {
            0.0
        }
    }
}

struct Trabajo {
    mensajes: Vec<(String, String)>,
    max_tokens: u32,
    resp: mpsc::Sender<Result<Salida, String>>,
}

pub struct Recepcionista {
    carpeta: PathBuf,
    fase: Mutex<Fase>,
    bajados: AtomicU64,
    cola: Mutex<Option<mpsc::Sender<Trabajo>>>,
    /// Chats locales en curso: el resumen espera a que no haya ninguno.
    chats: AtomicUsize,
    resumiendo: Mutex<HashSet<String>>,
    /// Ultimo resumen: (segundos, tokens, caracteres de entrada).
    ultimo_resumen: Mutex<Option<(f64, usize, usize)>>,
    /// Ultimo chat: (tok/s, ms del prompt, tokens generados).
    ultimo_chat: Mutex<Option<(f64, f64, usize)>>,
}

fn bloqueo<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Baja `url` a `<carpeta>/<nombre>` (retoma `<nombre>.part`), verifica tamano y sha256 y
/// devuelve la ruta. Si el archivo ya esta verificado no baja nada. `bajados` lleva el progreso.
pub fn asegurar(
    carpeta: &Path,
    nombre: &str,
    url: &str,
    tamano: u64,
    sha256: &str,
    bajados: &AtomicU64,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(carpeta).map_err(|e| format!("no se pudo crear {carpeta:?}: {e}"))?;
    let destino = carpeta.join(nombre);
    let marca = carpeta.join(format!("{nombre}.verificado"));
    let parcial = carpeta.join(format!("{nombre}.part"));
    let largo = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if largo(&destino) == Some(tamano) {
        let ok = std::fs::read_to_string(&marca).is_ok_and(|t| t.trim() == sha256)
            || dei_carga::sha256_archivo(&destino).is_ok_and(|h| h == sha256);
        if ok {
            let _ = std::fs::write(&marca, sha256);
            bajados.store(tamano, Ordering::Relaxed);
            return Ok(destino);
        }
        let _ = std::fs::remove_file(&destino);
    } else if destino.exists() {
        let _ = std::fs::remove_file(&destino);
    }
    let _ = std::fs::remove_file(&marca);
    let mut desde = largo(&parcial).unwrap_or(0);
    if desde > tamano {
        let _ = std::fs::remove_file(&parcial);
        desde = 0;
    }
    if desde < tamano {
        let agente: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(None)
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .build()
            .into();
        let mut pedido = agente.get(url);
        if desde > 0 {
            pedido = pedido.header("Range", format!("bytes={desde}-"));
        }
        let mut resp = pedido
            .call()
            .map_err(|e| format!("no se pudo bajar la recepcionista: {e}"))?;
        let estado = resp.status().as_u16();
        let mut f = match estado {
            206 => std::fs::OpenOptions::new().append(true).open(&parcial),
            200 => {
                desde = 0; // el servidor ignoro el Range: se empieza de cero
                std::fs::File::create(&parcial)
            }
            _ => return Err(format!("la descarga de la recepcionista dio HTTP {estado}")),
        }
        .map_err(|e| format!("no se pudo escribir {parcial:?}: {e}"))?;
        let mut cuerpo = resp.body_mut().as_reader();
        let mut buf = vec![0u8; 256 * 1024];
        let mut total = desde;
        bajados.store(total, Ordering::Relaxed);
        loop {
            let n = cuerpo
                .read(&mut buf)
                .map_err(|e| format!("se cortó la descarga de la recepcionista: {e}"))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n])
                .map_err(|e| format!("no se pudo escribir {parcial:?}: {e}"))?;
            total += n as u64;
            bajados.store(total, Ordering::Relaxed);
        }
        f.flush().map_err(|e| e.to_string())?;
    }
    if largo(&parcial) != Some(tamano) {
        return Err(format!(
            "la recepcionista bajó incompleta ({} de {tamano} bytes): se retoma al reintentar",
            largo(&parcial).unwrap_or(0)
        ));
    }
    let hash = dei_carga::sha256_archivo(&parcial).map_err(|e| e.to_string())?;
    if hash != sha256 {
        let _ = std::fs::remove_file(&parcial);
        return Err(format!(
            "la recepcionista bajada no coincide con el sha256 esperado ({hash})"
        ));
    }
    std::fs::rename(&parcial, &destino).map_err(|e| e.to_string())?;
    let _ = std::fs::write(&marca, sha256);
    Ok(destino)
}

/// Prompt de chat de la recepcionista: sistema + ultimos turnos que entran en el contexto.
pub fn mensajes_de_chat(turnos: &[Turno]) -> Vec<(String, String)> {
    let reservado = estimar_tokens(PROMPT) + MAX_TOKENS_CHAT as usize + 64;
    let presupuesto = (CONTEXTO as usize).saturating_sub(reservado);
    let mut m = vec![("system".to_string(), PROMPT.to_string())];
    m.extend(
        ultimos_que_entran(turnos, presupuesto)
            .iter()
            .map(|t| (t.rol.clone(), t.contenido.clone())),
    );
    m
}

fn cortar_chars(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        t.to_string()
    } else {
        format!("{}…", t.chars().take(max).collect::<String>())
    }
}

/// Mensajes del pedido de resumen: resumen anterior + turnos nuevos.
pub fn mensajes_de_resumen(previo: &str, nuevos: &[Turno]) -> Vec<(String, String)> {
    let mut texto = String::new();
    for t in nuevos {
        let quien = if t.rol == "user" {
            "Usuario"
        } else {
            "Asistente"
        };
        texto.push_str(&format!(
            "{quien}: {}\n",
            cortar_chars(&t.contenido, MAX_CARACTERES_RESUMEN)
        ));
    }
    let usuario = if previo.trim().is_empty() {
        format!(
            "Conversación:
{texto}
Resumen:"
        )
    } else {
        format!(
            "Resumen anterior (conservá sus datos):
{}

Mensajes nuevos:
{texto}
Resumen actualizado:",
            previo.trim()
        )
    };
    vec![
        (
            "system".into(),
            "Resumí la conversación en pocas frases, en el mismo idioma de la conversación.              Incluí siempre los nombres propios y los datos personales que dijo el usuario              (nombre, mascotas, lugares, números). Respondé solo con el resumen."
                .into(),
        ),
        ("user".into(), usuario),
    ]
}

/// Saca un bloque `<think>…</think>` si el modelo lo escribio igual.
fn sin_pensamiento(t: &str) -> String {
    match (t.find("<think>"), t.find("</think>")) {
        (Some(a), Some(b)) if b > a => format!("{}{}", &t[..a], &t[b + 8..]).trim().to_string(),
        _ => t.trim().to_string(),
    }
}

impl Recepcionista {
    pub fn nueva(carpeta: PathBuf) -> Recepcionista {
        Recepcionista {
            carpeta,
            fase: Mutex::new(Fase::Pendiente),
            bajados: AtomicU64::new(0),
            cola: Mutex::new(None),
            chats: AtomicUsize::new(0),
            resumiendo: Mutex::new(HashSet::new()),
            ultimo_resumen: Mutex::new(None),
            ultimo_chat: Mutex::new(None),
        }
    }

    pub fn fase(&self) -> Fase {
        bloqueo(&self.fase).clone()
    }

    pub fn bajados(&self) -> u64 {
        self.bajados.load(Ordering::Relaxed)
    }

    /// Todavia se esta bajando (o por empezar): "unirme" espera.
    pub fn bloquea_unirme(&self) -> bool {
        matches!(self.fase(), Fase::Pendiente | Fase::Bajando)
    }

    pub fn ruta(&self) -> PathBuf {
        match std::env::var_os(ENV_RUTA) {
            Some(r) => PathBuf::from(r),
            None => self.carpeta.join("recepcionista").join(NOMBRE),
        }
    }

    /// Marca la recepcionista lista sin bajar nada (pruebas con un GGUF propio).
    pub fn marcar_lista(&self) {
        *bloqueo(&self.fase) = Fase::Lista;
    }

    /// Lanza la descarga (si falta) en un hilo; al terminar queda `Lista`.
    pub fn arrancar(self: &Arc<Self>) {
        if std::env::var_os(ENV_RUTA).is_some() {
            self.marcar_lista();
            return;
        }
        *bloqueo(&self.fase) = Fase::Bajando;
        let yo = self.clone();
        std::thread::spawn(move || {
            let carpeta = yo.carpeta.join("recepcionista");
            let r = asegurar(&carpeta, NOMBRE, URL, TAMANO, SHA256, &yo.bajados);
            *bloqueo(&yo.fase) = match r {
                Ok(_) => Fase::Lista,
                Err(e) => Fase::Fallo(e),
            };
        });
    }

    /// Reintenta la descarga tras un fallo.
    pub fn reintentar(self: &Arc<Self>) {
        if matches!(self.fase(), Fase::Fallo(_)) {
            self.arrancar();
        }
    }

    /// El hilo que tiene el motor y el modelo cargados (se crea al primer uso). Prioridad baja,
    /// 2 hilos de calculo, sin tope compartido con el nodo.
    fn cola(&self) -> Result<mpsc::Sender<Trabajo>, String> {
        if self.fase() != Fase::Lista {
            return Err("la recepcionista todavía no está lista".into());
        }
        let mut g = bloqueo(&self.cola);
        if let Some(c) = g.as_ref() {
            return Ok(c.clone());
        }
        let ruta = self.ruta();
        let (tx, rx) = mpsc::channel::<Trabajo>();
        let (listo_tx, listo_rx) = mpsc::channel::<Result<(), String>>();
        std::thread::spawn(move || {
            dei_ggml::bajar_prioridad_hilo();
            let cargado = crate::iniciar_motor(false)
                .and_then(|m| crate::cargar(&m, &ruta).map(|modelo| (m, modelo)));
            let (motor, modelo) = match cargado {
                Ok(x) => {
                    let _ = listo_tx.send(Ok(()));
                    x
                }
                Err(e) => {
                    let _ = listo_tx.send(Err(e));
                    return;
                }
            };
            while let Ok(t) = rx.recv() {
                let r = modelo
                    .plantilla_chat_pensando(&t.mensajes, false)
                    .map_err(|e| e.to_string())
                    .and_then(|prompt| {
                        modelo
                            .generar_chat(
                                &motor,
                                &prompt,
                                &OpcionesGeneracion {
                                    max_tokens: t.max_tokens,
                                    contexto: CONTEXTO,
                                    hilos: HILOS,
                                },
                            )
                            .map_err(|e| e.to_string())
                    })
                    .map(|g| Salida {
                        texto: sin_pensamiento(&g.texto),
                        tokens: g.tokens.len(),
                        ms_prompt: g.ms_prompt,
                        ms_generacion: g.ms_generacion,
                    });
                let _ = t.resp.send(r);
            }
        });
        listo_rx
            .recv()
            .map_err(|_| "el hilo de la recepcionista se cayó al cargar".to_string())??;
        *g = Some(tx.clone());
        Ok(tx)
    }

    fn correr(&self, mensajes: Vec<(String, String)>, max_tokens: u32) -> Result<Salida, String> {
        let (resp, espera) = mpsc::channel();
        self.cola()?
            .send(Trabajo {
                mensajes,
                max_tokens,
                resp,
            })
            .map_err(|_| "el hilo de la recepcionista se cayó".to_string())?;
        espera
            .recv()
            .map_err(|_| "el hilo de la recepcionista se cayó".to_string())?
    }

    /// Responde en el chat local. Bloquea hasta terminar (llamar desde `spawn_blocking`).
    pub fn responder(&self, turnos: &[Turno]) -> Result<Salida, String> {
        self.chats.fetch_add(1, Ordering::SeqCst);
        let r = self.correr(mensajes_de_chat(turnos), MAX_TOKENS_CHAT);
        self.chats.fetch_sub(1, Ordering::SeqCst);
        if let Ok(s) = &r {
            *bloqueo(&self.ultimo_chat) = Some((s.tok_s(), s.ms_prompt, s.tokens));
        }
        r
    }

    /// Actualiza en segundo plano el resumen de la conversacion `id` (uno por conversacion a la
    /// vez; si llegan turnos mientras resume, vuelve a empezar). Espera a que no haya un chat
    /// local en curso: la PC "ociosa" es la que no esta atendiendo a la persona.
    pub fn resumir_en_segundo_plano(self: &Arc<Self>, almacen: Arc<Almacen>, id: String) {
        if self.fase() != Fase::Lista || !bloqueo(&self.resumiendo).insert(id.clone()) {
            return;
        }
        let yo = self.clone();
        std::thread::spawn(move || {
            loop {
                match yo.resumir_ahora(&almacen, &id) {
                    Ok(true) => continue,
                    Ok(false) => break,
                    Err(e) => {
                        eprintln!("recepcionista: no se pudo resumir {id}: {e}");
                        break;
                    }
                }
            }
            bloqueo(&yo.resumiendo).remove(&id);
        });
    }

    /// Un paso de resumen; `true` si quedaron turnos sin cubrir.
    fn resumir_ahora(&self, almacen: &Almacen, id: &str) -> Result<bool, String> {
        let c = almacen.leer(id)?;
        let hasta = c.turnos.len();
        if hasta <= c.resumen_hasta {
            return Ok(false);
        }
        while self.chats.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        // Si toda la conversacion entra en el contexto del resumidor se resume entera desde cero:
        // un 0,6B pierde datos viejos al reescribir un resumen previo. Si no, es incremental.
        let todo: usize = c
            .turnos
            .iter()
            .map(|t| estimar_tokens(&cortar_chars(&t.contenido, MAX_CARACTERES_RESUMEN)))
            .sum();
        let (previo, nuevos) = if todo <= PRESUPUESTO_RESUMEN_ENTERO {
            ("", &c.turnos[..])
        } else {
            (c.resumen.as_str(), &c.turnos[c.resumen_hasta..])
        };
        let entrada: usize = nuevos.iter().map(|t| t.contenido.chars().count()).sum();
        let inicio = Instant::now();
        let s = self.correr(mensajes_de_resumen(previo, nuevos), MAX_TOKENS_RESUMEN)?;
        *bloqueo(&self.ultimo_resumen) = Some((inicio.elapsed().as_secs_f64(), s.tokens, entrada));
        if s.texto.is_empty() {
            return Err("el resumen salió vacío".into());
        }
        almacen.guardar_resumen(id, &s.texto, hasta)?;
        Ok(almacen.leer(id)?.turnos.len() > hasta)
    }

    /// Bloquea hasta que no quede resumen en curso (pruebas y medicion).
    pub fn esperar_resumenes(&self, hasta: Duration) -> bool {
        let fin = Instant::now() + hasta;
        while Instant::now() < fin {
            if bloqueo(&self.resumiendo).is_empty() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        false
    }

    pub fn medidas(&self) -> serde_json::Value {
        let chat = *bloqueo(&self.ultimo_chat);
        let resumen = *bloqueo(&self.ultimo_resumen);
        serde_json::json!({
            "chat": chat.map(|(t, p, n)| serde_json::json!({"tok_s": t, "ms_prompt": p, "tokens": n})),
            "resumen": resumen.map(|(s, n, e)| serde_json::json!({"segundos": s, "tokens": n, "caracteres_entrada": e})),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Servidor minimo con soporte de `Range: bytes=N-` que sirve `datos`; `cortar_en`: la primera
    /// conexion corta a esa cantidad de bytes (simula un corte de la descarga).
    fn servidor(datos: Vec<u8>, cortar_en: Option<usize>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.gguf", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut primera = true;
            for s in l.incoming().flatten() {
                let mut lector = BufReader::new(s.try_clone().unwrap());
                let mut desde = 0usize;
                loop {
                    let mut linea = String::new();
                    if lector.read_line(&mut linea).unwrap_or(0) == 0 || linea.trim().is_empty() {
                        break;
                    }
                    if let Some(r) = linea.to_lowercase().strip_prefix("range: bytes=") {
                        desde = r.trim().trim_end_matches('-').parse().unwrap();
                    }
                }
                let mut s = s;
                let cuerpo = &datos[desde..];
                let (cabecera, mut cuerpo) = if desde > 0 {
                    (
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {desde}-{}/{}\r\nConnection: close\r\n\r\n",
                            cuerpo.len(),
                            datos.len() - 1,
                            datos.len()
                        ),
                        cuerpo,
                    )
                } else {
                    (
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            cuerpo.len()
                        ),
                        cuerpo,
                    )
                };
                let _ = s.write_all(cabecera.as_bytes());
                if let (true, Some(n)) = (primera, cortar_en) {
                    cuerpo = &cuerpo[..n];
                }
                primera = false;
                let _ = s.write_all(cuerpo);
            }
        });
        url
    }

    fn sha(datos: &[u8]) -> String {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x");
        std::fs::write(&p, datos).unwrap();
        dei_carga::sha256_archivo(&p).unwrap()
    }

    #[test]
    fn baja_verifica_y_la_segunda_vez_no_baja_nada() {
        let datos: Vec<u8> = (0..50_000u32).map(|i| (i % 251) as u8).collect();
        let url = servidor(datos.clone(), None);
        let d = tempfile::tempdir().unwrap();
        let prog = AtomicU64::new(0);
        let ruta = asegurar(d.path(), "m.gguf", &url, 50_000, &sha(&datos), &prog).unwrap();
        assert_eq!(std::fs::read(&ruta).unwrap(), datos);
        assert_eq!(prog.load(Ordering::Relaxed), 50_000);
        // Sin servidor: tiene que alcanzar con el archivo ya verificado.
        let r = asegurar(
            d.path(),
            "m.gguf",
            "http://127.0.0.1:1/x",
            50_000,
            &sha(&datos),
            &prog,
        );
        assert_eq!(r.unwrap(), ruta);
    }

    #[test]
    fn un_corte_se_retoma_con_range() {
        let datos: Vec<u8> = (0..40_000u32).map(|i| (i % 241) as u8).collect();
        let url = servidor(datos.clone(), Some(10_000));
        let d = tempfile::tempdir().unwrap();
        let prog = AtomicU64::new(0);
        let h = sha(&datos);
        let e = asegurar(d.path(), "m.gguf", &url, 40_000, &h, &prog).unwrap_err();
        assert!(e.contains("incompleta") || e.contains("cortó"), "{e}");
        let ruta = asegurar(d.path(), "m.gguf", &url, 40_000, &h, &prog).unwrap();
        assert_eq!(std::fs::read(ruta).unwrap(), datos);
    }

    #[test]
    fn un_archivo_corrupto_se_rechaza() {
        let datos = vec![7u8; 9_000];
        let url = servidor(datos, None);
        let d = tempfile::tempdir().unwrap();
        let e = asegurar(
            d.path(),
            "m.gguf",
            &url,
            9_000,
            &"0".repeat(64),
            &AtomicU64::new(0),
        )
        .unwrap_err();
        assert!(e.contains("sha256"), "{e}");
        assert!(!d.path().join("m.gguf").exists());
    }

    #[test]
    fn el_chat_arma_sistema_y_ultimos_turnos() {
        let mut t = Vec::new();
        for i in 0..200 {
            t.push(Turno::nuevo("user", &format!("{i} {}", "a".repeat(200))));
            t.push(Turno::nuevo(
                "assistant",
                &format!("{i} {}", "b".repeat(200)),
            ));
        }
        let m = mensajes_de_chat(&t);
        assert_eq!(m[0].0, "system");
        assert!(m[0].1.contains("Coadd"));
        assert!(m.len() < 60, "{}", m.len());
        assert_eq!(m[1].0, "user");
        assert!(m.last().unwrap().1.starts_with("199 "));
    }

    #[test]
    fn el_pedido_de_resumen_lleva_el_previo_y_los_turnos_nuevos() {
        let m = mensajes_de_resumen("Zoilo vive en Rosario.", &[Turno::nuevo("user", "hola")]);
        assert!(m[1].1.contains("Zoilo vive en Rosario."));
        assert!(m[1].1.contains("Usuario: hola"));
        assert!(
            mensajes_de_resumen("", &[])[1]
                .1
                .starts_with("Conversación:")
        );
    }

    #[test]
    fn unirme_espera_a_la_descarga_y_no_a_un_fallo() {
        let r = Recepcionista::nueva(PathBuf::from("no-existe"));
        assert!(r.bloquea_unirme());
        *bloqueo(&r.fase) = Fase::Fallo("sin internet".into());
        assert!(!r.bloquea_unirme());
        r.marcar_lista();
        assert!(!r.bloquea_unirme());
    }

    #[test]
    fn se_saca_el_bloque_de_pensamiento() {
        assert_eq!(sin_pensamiento("<think>\nx\n</think>\n\nHola"), "Hola");
        assert_eq!(sin_pensamiento("  Hola "), "Hola");
    }

    #[test]
    #[ignore = "baja 640 MB de Hugging Face"]
    fn descarga_real_verificada() {
        let d = tempfile::tempdir().unwrap();
        let carpeta = d.path().join("recepcionista");
        let prog = AtomicU64::new(0);
        let t = Instant::now();
        let ruta = asegurar(&carpeta, NOMBRE, URL, TAMANO, SHA256, &prog).unwrap();
        let bajada = t.elapsed().as_secs_f64();
        assert_eq!(std::fs::metadata(&ruta).unwrap().len(), TAMANO);
        assert_eq!(dei_carga::sha256_archivo(&ruta).unwrap(), SHA256);
        // Segunda vez: no baja nada (URL inalcanzable).
        let t = Instant::now();
        asegurar(
            &carpeta,
            NOMBRE,
            "http://127.0.0.1:1/x",
            TAMANO,
            SHA256,
            &prog,
        )
        .unwrap();
        eprintln!(
            "[medida] descarga real: {bajada:.1} s ({:.1} MB/s); segunda vez: {:.3} s",
            TAMANO as f64 / 1e6 / bajada,
            t.elapsed().as_secs_f64()
        );
    }
}
