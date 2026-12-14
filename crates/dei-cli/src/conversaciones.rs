// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K4: conversaciones guardadas solo en esta PC (`Documentos\Coadd\conversaciones`, un JSON por
//! conversacion) y armado del pedido con resumen + ultimos turnos cuando el historial no entra.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Origen de una conversacion: el chat del modelo de la red.
pub const ORIGEN_RED: &str = "red";
/// Origen de una conversacion: el chat local con la recepcionista.
pub const ORIGEN_RECEPCIONISTA: &str = "recepcionista";
const ENV_CARPETA: &str = "DEI_CONVERSACIONES";
const LARGO_TITULO: usize = 48;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Turno {
    /// `user` o `assistant`.
    pub rol: String,
    pub contenido: String,
}

impl Turno {
    pub fn nuevo(rol: &str, contenido: &str) -> Turno {
        Turno {
            rol: rol.into(),
            contenido: contenido.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conversacion {
    pub id: String,
    pub titulo: String,
    pub origen: String,
    /// Segundos Unix de creacion y de la ultima modificacion.
    pub creada: u64,
    pub actualizada: u64,
    pub turnos: Vec<Turno>,
    /// Resumen de la recepcionista (vacio hasta que se genera).
    #[serde(default)]
    pub resumen: String,
    /// Cuantos turnos cubre `resumen`.
    #[serde(default)]
    pub resumen_hasta: usize,
}

impl Conversacion {
    /// Conversacion sin guardar (la primera pregunta todavia no se mando).
    pub fn vacia(origen: &str) -> Conversacion {
        Conversacion {
            id: String::new(),
            titulo: String::new(),
            origen: origen.into(),
            creada: 0,
            actualizada: 0,
            turnos: Vec::new(),
            resumen: String::new(),
            resumen_hasta: 0,
        }
    }
}

fn ahora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// K6: `<datos>/conversaciones` (en Windows, `%LOCALAPPDATA%\Coadd\conversaciones`);
/// `DEI_CONVERSACIONES` la reemplaza (pruebas).
pub fn carpeta_conversaciones(datos: &Path) -> PathBuf {
    std::env::var_os(ENV_CARPETA).map_or_else(|| datos.join("conversaciones"), PathBuf::from)
}

/// La carpeta de K4 (`Documentos\Coadd\conversaciones`), de donde se migra. `None` si
/// `DEI_CONVERSACIONES` esta puesta (pruebas: nunca se toca el Documentos real).
pub fn carpeta_antigua() -> Option<PathBuf> {
    if std::env::var_os(ENV_CARPETA).is_some() {
        return None;
    }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(casa)
            .join("Documents")
            .join("Suma")
            .join("conversaciones"),
    )
}

/// Un id valido es lo que genera `Almacen::nueva`: sin barras ni puntos, no sale de la carpeta.
pub fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn titulo_de(texto: &str) -> String {
    let t: String = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= LARGO_TITULO {
        t
    } else {
        let corto: String = t.chars().take(LARGO_TITULO).collect();
        format!("{corto}…")
    }
}

pub struct Almacen {
    carpeta: PathBuf,
    /// Serializa leer-modificar-escribir (el resumen en segundo plano y los turnos nuevos).
    cerrojo: Mutex<()>,
}

impl Almacen {
    pub fn nuevo(carpeta: PathBuf) -> Almacen {
        Almacen {
            carpeta,
            cerrojo: Mutex::new(()),
        }
    }

    pub fn carpeta(&self) -> &Path {
        &self.carpeta
    }

    fn ruta(&self, id: &str) -> PathBuf {
        self.carpeta.join(format!("{id}.json"))
    }

    fn cerrar(&self) -> std::sync::MutexGuard<'_, ()> {
        self.cerrojo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn escribir(&self, c: &Conversacion) -> Result<(), String> {
        std::fs::create_dir_all(&self.carpeta).map_err(|e| e.to_string())?;
        let texto = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
        // Se escribe aparte y se renombra: un corte a mitad no deja un JSON a medias.
        let tmp = self.carpeta.join(format!("{}.tmp", c.id));
        std::fs::write(&tmp, texto).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, self.ruta(&c.id)).map_err(|e| e.to_string())
    }

    fn leer_sin_cerrojo(&self, id: &str) -> Result<Conversacion, String> {
        if !id_valido(id) {
            return Err("id de conversación inválido".into());
        }
        let t = std::fs::read_to_string(self.ruta(id))
            .map_err(|e| format!("no se pudo leer la conversación {id}: {e}"))?;
        serde_json::from_str(&t).map_err(|e| format!("la conversación {id} está dañada: {e}"))
    }

    pub fn leer(&self, id: &str) -> Result<Conversacion, String> {
        let _g = self.cerrar();
        self.leer_sin_cerrojo(id)
    }

    /// Agrega un par usuario/asistente; crea la conversacion si `id` es `None`. `previos`: turnos
    /// con que arranca una conversacion nueva (la presentacion de la recepcionista).
    pub fn agregar_turno(
        &self,
        id: Option<&str>,
        origen: &str,
        previos: &[Turno],
        usuario: &str,
        asistente: &str,
    ) -> Result<Conversacion, String> {
        let _g = self.cerrar();
        let mut c = match id {
            Some(id) => self.leer_sin_cerrojo(id)?,
            None => {
                let t = ahora();
                Conversacion {
                    id: format!("{t}-{:04x}", rand::random::<u16>()),
                    titulo: titulo_de(usuario),
                    origen: origen.into(),
                    creada: t,
                    actualizada: t,
                    turnos: previos.to_vec(),
                    resumen: String::new(),
                    resumen_hasta: 0,
                }
            }
        };
        c.turnos.push(Turno::nuevo("user", usuario));
        c.turnos.push(Turno::nuevo("assistant", asistente));
        c.actualizada = ahora();
        self.escribir(&c)?;
        Ok(c)
    }

    /// Guarda el resumen si la conversacion sigue existiendo y `hasta` no retrocede.
    pub fn guardar_resumen(&self, id: &str, resumen: &str, hasta: usize) -> Result<(), String> {
        let _g = self.cerrar();
        let mut c = self.leer_sin_cerrojo(id)?;
        if hasta < c.resumen_hasta {
            return Ok(());
        }
        c.resumen = resumen.trim().to_string();
        c.resumen_hasta = hasta.min(c.turnos.len());
        self.escribir(&c)
    }

    /// Las conversaciones, la mas reciente primero. Un archivo ilegible se saltea.
    pub fn listar(&self) -> Vec<Conversacion> {
        let _g = self.cerrar();
        let Ok(dir) = std::fs::read_dir(&self.carpeta) else {
            return Vec::new();
        };
        let mut v: Vec<Conversacion> = dir
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .filter_map(|t| serde_json::from_str(&t).ok())
            .collect();
        v.sort_by(|a, b| b.actualizada.cmp(&a.actualizada).then(b.id.cmp(&a.id)));
        v
    }

    /// Borra todos los `.json` de la carpeta; devuelve cuantos.
    pub fn borrar_todas(&self) -> Result<usize, String> {
        let _g = self.cerrar();
        let Ok(dir) = std::fs::read_dir(&self.carpeta) else {
            return Ok(0);
        };
        let mut n = 0;
        for p in dir.filter_map(Result::ok).map(|e| e.path()) {
            if p.extension().is_some_and(|x| x == "json") {
                std::fs::remove_file(&p).map_err(|e| format!("no se pudo borrar {p:?}: {e}"))?;
                n += 1;
            }
        }
        Ok(n)
    }
}

impl Almacen {
    /// K6: mueve los `.json` validos de `origen` (la carpeta de K4 en Documentos) a esta carpeta.
    /// No pisa una conversacion que ya este aca (esa queda en `origen`). Devuelve cuantas movio.
    pub fn migrar_desde(&self, origen: &Path) -> Result<usize, String> {
        let _g = self.cerrar();
        let Ok(dir) = std::fs::read_dir(origen) else {
            return Ok(0);
        };
        let mut movidas = 0;
        for p in dir.filter_map(Result::ok).map(|e| e.path()) {
            let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            let valido = p.extension().is_some_and(|x| x == "json")
                && id_valido(id)
                && std::fs::read_to_string(&p)
                    .is_ok_and(|t| serde_json::from_str::<Conversacion>(&t).is_ok());
            if !valido || self.ruta(id).exists() {
                continue;
            }
            std::fs::create_dir_all(&self.carpeta).map_err(|e| e.to_string())?;
            std::fs::copy(&p, self.ruta(id))
                .map_err(|e| format!("no se pudo copiar {p:?}: {e}"))?;
            // Recien con la copia hecha se borra el original.
            std::fs::remove_file(&p).map_err(|e| format!("no se pudo borrar {p:?}: {e}"))?;
            movidas += 1;
        }
        // Si quedo vacia (y solo entonces) se saca; `remove_dir` no borra carpetas con contenido.
        let _ = std::fs::remove_dir(origen);
        Ok(movidas)
    }

    /// K6: guarda conversaciones importadas con ids nuevos (nunca pisa una existente).
    pub fn importar(&self, convs: Vec<Conversacion>) -> Result<Vec<String>, String> {
        let _g = self.cerrar();
        let mut ids = Vec::new();
        for mut c in convs {
            let t = ahora();
            c.id = loop {
                let id = format!("{t}-{:04x}", rand::random::<u16>());
                if !self.ruta(&id).exists() {
                    break id;
                }
            };
            c.actualizada = if c.creada == 0 { t } else { c.creada };
            if c.creada == 0 {
                c.creada = t;
            }
            self.escribir(&c)?;
            ids.push(c.id);
        }
        Ok(ids)
    }
}

// ---------------------------------------------------------------- Markdown (K6)

/// (anio, mes, dia) de un dia contado desde 1970-01-01 (algoritmo de Hinnant, dominio publico).
fn civil_de_dias(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(mes <= 2), mes, dia)
}

fn dias_de_civil(anio: i64, mes: i64, dia: i64) -> i64 {
    let a = anio - i64::from(mes <= 2);
    let era = a.div_euclid(400);
    let yoe = a.rem_euclid(400);
    let doy = (153 * (if mes > 2 { mes - 3 } else { mes + 9 }) + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `2026-12-09 08:30 UTC`.
fn fecha_texto(seg: u64) -> String {
    let seg = i64::try_from(seg).unwrap_or(0);
    let (a, m, d) = civil_de_dias(seg.div_euclid(86_400));
    let r = seg.rem_euclid(86_400);
    format!(
        "{a:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        r / 3600,
        r % 3600 / 60
    )
}

/// Lee `2026-12-09`, `2026-12-09 08:30`, `2026-12-09T08:30:15Z`, con o sin ` UTC`.
fn fecha_de_texto(t: &str) -> Option<u64> {
    let t = t.trim().to_lowercase();
    let t = t.trim_end_matches("utc").trim().trim_end_matches('z');
    let (f, h) = t.split_once([' ', 't']).unwrap_or((t, ""));
    let mut p = f.split('-').map(|x| x.trim().parse::<i64>().ok());
    let (a, m, d) = (p.next()??, p.next()??, p.next()??);
    if !(1970..=9999).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut hm = h.trim().split(':').map(|x| x.trim().parse::<i64>().ok());
    let (hh, mm, ss) = (
        hm.next().flatten().unwrap_or(0),
        hm.next().flatten().unwrap_or(0),
        hm.next().flatten().unwrap_or(0),
    );
    u64::try_from(dias_de_civil(a, m, d) * 86_400 + hh * 3600 + mm * 60 + ss).ok()
}

/// `Some(rol)` si la linea es un encabezado de turno (`## Vos`, `## Coadd`, y alias a mano).
fn rol_de_linea(l: &str) -> Option<&'static str> {
    let l = l.trim();
    let resto = l.strip_prefix("###").or_else(|| l.strip_prefix("##"))?;
    if resto.starts_with('#') {
        return None;
    }
    let nombre = resto.trim().trim_end_matches(':').trim().to_lowercase();
    match nombre.as_str() {
        "vos" | "usuario" | "user" | "yo" | "tu" | "tú" | "humano" => Some("user"),
        "suma" | "coadd" | "asistente" | "assistant" | "recepcionista" | "ia" | "modelo" => {
            Some("assistant")
        }
        _ => None,
    }
}

fn es_titulo(l: &str) -> bool {
    l.starts_with("# ") || l.trim_end() == "#"
}

/// Una linea del contenido que se leeria como estructura se marca con `\` al exportar.
fn necesita_escape(l: &str) -> bool {
    es_titulo(l) || rol_de_linea(l).is_some() || l.starts_with('\\')
}

fn escapar(texto: &str) -> String {
    let v: Vec<String> = texto
        .lines()
        .map(|l| {
            if necesita_escape(l) {
                format!("\\{l}")
            } else {
                l.to_string()
            }
        })
        .collect();
    v.join("\n")
}

fn desescapar(l: &str) -> &str {
    match l.strip_prefix('\\') {
        Some(r) if necesita_escape(r) => r,
        _ => l,
    }
}

/// La conversacion como Markdown: titulo, fecha y turnos `## Vos` / `## Coadd`.
pub fn a_markdown(c: &Conversacion) -> String {
    let titulo = if c.titulo.trim().is_empty() {
        "(sin título)"
    } else {
        c.titulo.trim()
    };
    let titulo = titulo.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s = format!(
        "# {titulo}\n\nFecha: {}\nOrigen: {}\n",
        fecha_texto(c.creada),
        c.origen
    );
    for t in &c.turnos {
        let quien = if t.rol == "user" { "Vos" } else { "Coadd" };
        s.push_str(&format!(
            "\n## {quien}\n\n{}\n",
            escapar(t.contenido.trim())
        ));
    }
    s
}

/// Lee Markdown (el de `a_markdown` o uno editado a mano) y devuelve las conversaciones que
/// encuentra: cada `# Titulo` abre una nueva; los turnos son `## Vos` / `## Coadd` (o alias).
/// Tolera CRLF, BOM, sin titulo, sin fecha, lineas en blanco de mas. Sin turnos: se descarta.
/// Los ids quedan vacios: `Almacen::importar` los asigna.
pub fn desde_markdown(texto: &str) -> Vec<Conversacion> {
    struct Borrador {
        titulo: String,
        creada: u64,
        origen: String,
        turnos: Vec<Turno>,
        actual: Option<(&'static str, Vec<String>)>,
    }
    fn cerrar_turno(b: &mut Borrador) {
        if let Some((rol, lineas)) = b.actual.take() {
            let c = lineas.join("\n");
            if !c.trim().is_empty() {
                b.turnos.push(Turno::nuevo(rol, c.trim()));
            }
        }
    }
    fn nuevo(titulo: &str) -> Borrador {
        Borrador {
            titulo: titulo.trim().into(),
            creada: 0,
            origen: ORIGEN_RED.into(),
            turnos: Vec::new(),
            actual: None,
        }
    }
    fn terminar(mut b: Borrador, fuera: &mut Vec<Conversacion>) {
        cerrar_turno(&mut b);
        if b.turnos.is_empty() {
            return;
        }
        let titulo = if b.titulo.is_empty() {
            let primero = b
                .turnos
                .iter()
                .find(|t| t.rol == "user")
                .unwrap_or(&b.turnos[0]);
            titulo_de(&primero.contenido)
        } else {
            titulo_de(&b.titulo)
        };
        fuera.push(Conversacion {
            id: String::new(),
            titulo,
            origen: b.origen,
            creada: b.creada,
            actualizada: b.creada,
            turnos: b.turnos,
            resumen: String::new(),
            resumen_hasta: 0,
        });
    }

    let mut fuera = Vec::new();
    let mut b: Option<Borrador> = None;
    for linea in texto.trim_start_matches('\u{feff}').lines() {
        if let Some(rol) = rol_de_linea(linea) {
            let cur = b.get_or_insert_with(|| nuevo(""));
            cerrar_turno(cur);
            cur.actual = Some((rol, Vec::new()));
        } else if es_titulo(linea) {
            if let Some(x) = b.take() {
                terminar(x, &mut fuera);
            }
            b = Some(nuevo(linea.trim_start_matches('#')));
        } else if let Some(cur) = b.as_mut() {
            if let Some((_, lineas)) = cur.actual.as_mut() {
                lineas.push(desescapar(linea).to_string());
            } else {
                let minus = linea.trim().to_lowercase();
                if let Some(v) = minus.strip_prefix("fecha:") {
                    cur.creada = fecha_de_texto(v).unwrap_or(0);
                } else if let Some(v) = minus.strip_prefix("origen:")
                    && v.trim() == ORIGEN_RECEPCIONISTA
                {
                    cur.origen = ORIGEN_RECEPCIONISTA.into();
                }
            }
        }
    }
    if let Some(x) = b {
        terminar(x, &mut fuera);
    }
    fuera
}

/// Estimacion de tokens (conservadora: ~3 caracteres por token en español/ingles con Qwen).
/// El coordinador cuenta con el tokenizador real; si se pasa, recorta como en K3a.
pub fn estimar_tokens(texto: &str) -> usize {
    texto.chars().count().div_ceil(3) + 8
}

/// Los ultimos turnos que entran en `presupuesto` tokens (siempre el ultimo, aunque no entre), y
/// que arrancan en un turno del usuario.
pub fn ultimos_que_entran(turnos: &[Turno], presupuesto: usize) -> &[Turno] {
    let mut gastado = 0;
    let mut desde = turnos.len();
    while desde > 0 {
        let costo = estimar_tokens(&turnos[desde - 1].contenido);
        if gastado + costo > presupuesto && desde < turnos.len() {
            break;
        }
        gastado += costo;
        desde -= 1;
    }
    while desde + 1 < turnos.len() && turnos[desde].rol != "user" {
        desde += 1;
    }
    &turnos[desde..]
}

#[derive(Debug, PartialEq)]
pub struct Pedido {
    /// Mensajes para `/v1/chat/completions`.
    pub mensajes: Vec<Turno>,
    pub usando_resumen: bool,
}

/// Arma los mensajes de un pedido a la red. Si todo el historial + el mensaje nuevo entran en
/// `presupuesto` tokens, van enteros. Si no y hay resumen, va el resumen (como mensaje `system`)
/// + los ultimos turnos que entran. Sin resumen va todo y el coordinador recorta como en K3a.
pub fn armar_pedido(c: &Conversacion, nuevo: &str, presupuesto: usize) -> Pedido {
    let mut todos = c.turnos.clone();
    todos.push(Turno::nuevo("user", nuevo));
    let total: usize = todos.iter().map(|t| estimar_tokens(&t.contenido)).sum();
    if total <= presupuesto || c.resumen.trim().is_empty() {
        return Pedido {
            mensajes: todos,
            usando_resumen: false,
        };
    }
    let texto = format!(
        "Resumen de la conversación hasta ahora (lo escribió la recepcionista; los mensajes \
         anteriores ya no se mandan): {}",
        c.resumen.trim()
    );
    let resto = presupuesto.saturating_sub(estimar_tokens(&texto));
    let mut mensajes = vec![Turno::nuevo("system", &texto)];
    mensajes.extend_from_slice(ultimos_que_entran(&todos, resto));
    Pedido {
        mensajes,
        usando_resumen: true,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn conv_larga(n: usize) -> Conversacion {
        let mut turnos = Vec::new();
        for i in 0..n {
            turnos.push(Turno::nuevo(
                "user",
                &format!("pregunta {i} {}", "x".repeat(90)),
            ));
            turnos.push(Turno::nuevo(
                "assistant",
                &format!("respuesta {i} {}", "y".repeat(90)),
            ));
        }
        Conversacion {
            id: "1-0000".into(),
            titulo: "t".into(),
            origen: ORIGEN_RED.into(),
            creada: 1,
            actualizada: 1,
            turnos,
            resumen: "Me llamo Zoilo.".into(),
            resumen_hasta: 2,
        }
    }

    #[test]
    fn guarda_lee_y_lista_tras_reabrir() {
        let d = tempfile::tempdir().unwrap();
        let a = Almacen::nuevo(d.path().join("conv"));
        let previo = [Turno::nuevo("assistant", "Hola, soy la recepcionista.")];
        let c = a
            .agregar_turno(
                None,
                ORIGEN_RECEPCIONISTA,
                &previo,
                "¿Qué es Coadd?",
                "Una red.",
            )
            .unwrap();
        assert_eq!(c.turnos.len(), 3);
        assert_eq!(c.titulo, "¿Qué es Coadd?");
        let c2 = a
            .agregar_turno(Some(&c.id), "", &[], "Gracias", "De nada")
            .unwrap();
        assert_eq!(c2.turnos.len(), 5);
        // Un Almacen nuevo sobre la misma carpeta = reiniciar la app.
        let b = Almacen::nuevo(d.path().join("conv"));
        let leida = b.leer(&c.id).unwrap();
        assert_eq!(leida, c2);
        assert_eq!(b.listar().len(), 1);
        assert_eq!(b.listar()[0].id, c.id);
    }

    #[test]
    fn el_resumen_se_guarda_y_no_retrocede() {
        let d = tempfile::tempdir().unwrap();
        let a = Almacen::nuevo(d.path().to_path_buf());
        let c = a
            .agregar_turno(None, ORIGEN_RED, &[], "hola", "chau")
            .unwrap();
        a.guardar_resumen(&c.id, " Saludo. ", 2).unwrap();
        a.guardar_resumen(&c.id, "viejo", 0).unwrap();
        let l = a.leer(&c.id).unwrap();
        assert_eq!((l.resumen.as_str(), l.resumen_hasta), ("Saludo.", 2));
    }

    #[test]
    fn borrar_todas_solo_toca_los_json_y_los_ids_no_salen_de_la_carpeta() {
        let d = tempfile::tempdir().unwrap();
        let a = Almacen::nuevo(d.path().to_path_buf());
        a.agregar_turno(None, ORIGEN_RED, &[], "uno", "dos")
            .unwrap();
        a.agregar_turno(None, ORIGEN_RED, &[], "tres", "cuatro")
            .unwrap();
        std::fs::write(d.path().join("notas.txt"), "x").unwrap();
        assert!(a.borrar_todas().unwrap() >= 1);
        assert!(a.listar().is_empty());
        assert!(d.path().join("notas.txt").exists());
        assert!(a.leer("../x").is_err());
        assert!(!id_valido("a.b") && !id_valido("") && id_valido("17-ab"));
        assert_eq!(
            Almacen::nuevo(d.path().join("no-existe")).borrar_todas(),
            Ok(0)
        );
    }

    #[test]
    fn titulo_corto_y_con_puntos_suspensivos() {
        assert_eq!(titulo_de("  hola \n  mundo "), "hola mundo");
        assert!(titulo_de(&"ñ".repeat(100)).ends_with('…'));
    }

    #[test]
    fn si_entra_se_manda_todo_aunque_haya_resumen() {
        let c = conv_larga(2);
        let p = armar_pedido(&c, "hola", 10_000);
        assert!(!p.usando_resumen);
        assert_eq!(p.mensajes.len(), 5);
    }

    #[test]
    fn sin_resumen_se_manda_todo_para_que_recorte_el_coordinador() {
        let mut c = conv_larga(10);
        c.resumen.clear();
        let p = armar_pedido(&c, "hola", 300);
        assert!(!p.usando_resumen);
        assert_eq!(p.mensajes.len(), 21);
    }

    #[test]
    fn si_no_entra_va_el_resumen_mas_los_ultimos_turnos() {
        let c = conv_larga(10);
        let p = armar_pedido(&c, "mensaje nuevo", 300);
        assert!(p.usando_resumen);
        assert_eq!(p.mensajes[0].rol, "system");
        assert!(p.mensajes[0].contenido.contains("Zoilo"));
        let ultimo = p.mensajes.last().unwrap();
        assert_eq!(ultimo, &Turno::nuevo("user", "mensaje nuevo"));
        // Los turnos que sobreviven son los mas nuevos, en orden y arrancando en el usuario.
        assert_eq!(p.mensajes[1].rol, "user");
        assert!(p.mensajes[1].contenido.starts_with("pregunta "));
        assert!(p.mensajes.len() < 21);
        let gasto: usize = p
            .mensajes
            .iter()
            .map(|t| estimar_tokens(&t.contenido))
            .sum();
        assert!(gasto <= 300, "gasto {gasto}");
    }

    #[test]
    fn el_mensaje_nuevo_va_siempre_aunque_no_entre() {
        let c = conv_larga(3);
        let p = armar_pedido(&c, &"z".repeat(3000), 100);
        assert!(p.usando_resumen);
        assert_eq!(p.mensajes.len(), 2);
        assert_eq!(p.mensajes[1].rol, "user");
    }

    #[test]
    fn migra_sin_pisar_y_deja_lo_que_no_es_suyo() {
        let d = tempfile::tempdir().unwrap();
        let viejo = Almacen::nuevo(d.path().join("documentos"));
        let a = viejo
            .agregar_turno(None, ORIGEN_RED, &[], "uno", "dos")
            .unwrap();
        let b = viejo
            .agregar_turno(None, ORIGEN_RED, &[], "tres", "cuatro")
            .unwrap();
        std::fs::write(d.path().join("documentos").join("roto.json"), "no es json").unwrap();
        let nuevo = Almacen::nuevo(d.path().join("appdata"));
        // Una igual ya esta en la carpeta nueva: no se pisa y queda donde estaba.
        std::fs::create_dir_all(nuevo.carpeta()).unwrap();
        std::fs::write(
            nuevo.carpeta().join(format!("{}.json", b.id)),
            std::fs::read_to_string(d.path().join("documentos").join(format!("{}.json", b.id)))
                .unwrap()
                .replace("tres", "TRES"),
        )
        .unwrap();
        assert_eq!(nuevo.migrar_desde(viejo.carpeta()), Ok(1));
        assert_eq!(nuevo.leer(&a.id).unwrap(), a);
        assert_eq!(nuevo.leer(&b.id).unwrap().turnos[0].contenido, "TRES");
        assert!(viejo.carpeta().join("roto.json").exists());
        assert!(viejo.carpeta().join(format!("{}.json", b.id)).exists());
        assert!(!viejo.carpeta().join(format!("{}.json", a.id)).exists());
        // Segunda vez: nada que mover. Origen inexistente: tampoco.
        assert_eq!(nuevo.migrar_desde(viejo.carpeta()), Ok(0));
        assert_eq!(nuevo.migrar_desde(&d.path().join("no-existe")), Ok(0));
        // Una carpeta que queda vacia se saca.
        let solo = Almacen::nuevo(d.path().join("solo"));
        solo.agregar_turno(None, ORIGEN_RED, &[], "x", "y").unwrap();
        assert_eq!(nuevo.migrar_desde(solo.carpeta()), Ok(1));
        assert!(!solo.carpeta().exists());
    }

    #[test]
    fn fechas_ida_y_vuelta() {
        assert_eq!(fecha_texto(0), "1970-01-01 00:00 UTC");
        for seg in [0, 86_399, 951_782_400, 1_796_805_000, 4_102_444_800] {
            let t = fecha_texto(seg);
            assert_eq!(fecha_de_texto(&t), Some(seg / 60 * 60), "{t}");
        }
        assert_eq!(fecha_texto(1_796_805_000), "2026-12-09 08:30 UTC");
        assert_eq!(fecha_de_texto("2026-12-09"), Some(1_796_774_400));
        assert_eq!(fecha_de_texto("2026-12-09T08:30:15Z"), Some(1_796_805_015));
        assert_eq!(fecha_de_texto("ayer"), None);
        assert_eq!(fecha_de_texto("2026-13-40"), None);
    }

    #[test]
    fn markdown_ida_y_vuelta_con_contenido_que_parece_estructura() {
        let c = Conversacion {
            id: "1-0000".into(),
            titulo: "Una charla".into(),
            origen: ORIGEN_RECEPCIONISTA.into(),
            creada: 1_796_805_000,
            actualizada: 1_796_805_000,
            turnos: vec![
                Turno::nuevo("assistant", "Hola, soy Coadd."),
                Turno::nuevo("user", "Mostrame:\n# Titulo\n## Vos\n\\## Coadd\n\ncódigo"),
                Turno::nuevo(
                    "assistant",
                    "## Resumen\n\n- uno\n- dos\n\n```\n# comentario\n```",
                ),
            ],
            resumen: String::new(),
            resumen_hasta: 0,
        };
        let md = a_markdown(&c);
        assert!(
            md.starts_with("# Una charla\n\nFecha: 2026-12-09 08:30 UTC\nOrigen: recepcionista\n")
        );
        assert!(md.contains("\n## Vos\n") && md.contains("\n## Coadd\n"));
        let v = desde_markdown(&md);
        assert_eq!(v.len(), 1, "{md}");
        let r = &v[0];
        assert_eq!(
            (r.titulo.as_str(), r.origen.as_str(), r.creada),
            ("Una charla", ORIGEN_RECEPCIONISTA, 1_796_805_000)
        );
        assert_eq!(r.turnos, c.turnos);
        // `importar` les da ids nuevos y no pisa nada.
        let d = tempfile::tempdir().unwrap();
        let a = Almacen::nuevo(d.path().to_path_buf());
        let ids = a.importar(v).unwrap();
        assert_eq!(a.leer(&ids[0]).unwrap().turnos, c.turnos);
        assert_eq!(a.listar()[0].actualizada, 1_796_805_000);
    }

    #[test]
    fn markdown_editado_a_mano_se_lee_igual() {
        let md = "\u{feff}Notas sueltas que no son nada\r\n\r\n# Receta de la abuela\r\nfecha:  2026-12-01 \r\n\r\n\r\n\
                  ### usuario:\r\n\r\n\r\n¿Cómo hago un bizcochuelo?\r\n\r\n\
                  ## ASISTENTE\r\nCon huevos.\r\n\r\nY harina.\r\n\r\n## Vos\r\n\r\n## Coadd\r\nTurno vacío antes.\r\n\
                  \r\n# Sin turnos\r\n\r\n\
                  Solo texto\r\n";
        let v = desde_markdown(md);
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].titulo, "Receta de la abuela");
        assert_eq!(v[0].creada, 1_796_083_200);
        assert_eq!(
            v[0].turnos,
            vec![
                Turno::nuevo("user", "¿Cómo hago un bizcochuelo?"),
                Turno::nuevo("assistant", "Con huevos.\n\nY harina."),
                Turno::nuevo("assistant", "Turno vacío antes."),
            ]
        );
        // Sin titulo: sale del primer mensaje del usuario; sin fecha: 0 (importar pone "ahora").
        let v2 = desde_markdown("## Yo\r\nHola sin título\r\n## Coadd\r\nChau\r\n");
        assert_eq!(
            (v2[0].titulo.as_str(), v2[0].creada),
            ("Hola sin título", 0)
        );
        let v = [v, v2].concat();
        assert!(desde_markdown("nada de nada\n\n# Solo titulo\n").is_empty());
        assert!(desde_markdown("").is_empty());
        let d = tempfile::tempdir().unwrap();
        let a = Almacen::nuevo(d.path().to_path_buf());
        a.importar(v).unwrap();
        assert!(a.listar().iter().all(|c| c.creada > 0 && c.actualizada > 0));
    }
}
