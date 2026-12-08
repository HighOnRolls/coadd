// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! K4: conversaciones guardadas solo en esta PC (`Documentos\Suma\conversaciones`, un JSON por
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

/// `<Documentos>\Suma\conversaciones`; `DEI_CONVERSACIONES` la reemplaza (pruebas).
pub fn carpeta_conversaciones() -> Option<PathBuf> {
    if let Some(c) = std::env::var_os(ENV_CARPETA) {
        return Some(PathBuf::from(c));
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
                "¿Qué es Suma?",
                "Una red.",
            )
            .unwrap();
        assert_eq!(c.turnos.len(), 3);
        assert_eq!(c.titulo, "¿Qué es Suma?");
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
}
