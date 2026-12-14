// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Pasar al respaldo y reprocesar (T2.4, R3). Si durante una generacion cae un nodo del plan,
//! el coordinador elige un respaldo con los nodos vivos (`respaldo_para`, T2.1), le reasigna a
//! cada nodo vivo su bloque, abre sesiones nuevas (sin cache vieja) y vuelve a procesar
//! prompt + tokens ya generados; despues sigue generando. Sin copiar la cache (ADR 0023).
//! T2.5 (R3b): el respaldo tambien se usa desde el comienzo de un pedido si el nodo todavia no
//! volvio (`armar`), y al volver se reasignan los bloques del plan principal (ver `servir.rs`).
//! Al cambiar de bloque local se suelta el viejo ANTES de cargar el nuevo (`reemplazar`).

use std::cell::OnceCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dei_ggml::{Modelo, Motor, SesionBloque};
use dei_red::mensajes::Muestreo;
use dei_red::{Conexion, PeerId, Red};

use crate::generar::{
    Coordinador, LOTE_PREFILL, abrir_sesiones, conectar_en, id_de_sesion, nombre_de,
};
use crate::plan::{Plan, Respaldo, respaldo_para};

/// Cuanto se espera, tras un error de red, a que el latido marque a algun nodo como caido.
const ESPERA_DETECCION: Duration = Duration::from_secs(2);

/// T3.15 + K3b: plazo total para que un nodo caido vuelva cuando no hay respaldo (60 s por defecto;
/// `DEI_PLAZO_VUELTA_S` lo cambia), y primera espera entre intentos (se duplica: 0,5 / 1 / 2 / 4 s).
const PLAZO_VUELTA_DEFECTO_S: u64 = 60;
/// Tope de cada espera entre intentos: el nodo vuelve rapido (re-reserva), no hay que dormir de mas.
const ESPERA_VUELTA_MAX: Duration = Duration::from_secs(2);

fn plazo_vuelta() -> Duration {
    let s = std::env::var("DEI_PLAZO_VUELTA_S")
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .filter(|s| *s > 0)
        .unwrap_or(PLAZO_VUELTA_DEFECTO_S);
    Duration::from_secs(s)
}
const ESPERA_VUELTA_INICIAL: Duration = Duration::from_millis(500);

pub const ENCABEZADO_CSV: &str = "hora_unix_ms,nodo,causa,ms_deteccion,ms_recarga,ms_reproceso,ms_primer_token,respaldo,ms_vuelta";

/// Indice del nodo del plan principal con ese PeerId.
pub fn indice_de(plan: &Plan, peer: PeerId) -> Option<usize> {
    plan.nodos
        .iter()
        .position(|n| n.direccion().is_ok_and(|(_, p)| p == peer))
}

/// Respaldo para el plan una vez descontados los nodos `caidos`; error claro si no hay ninguno.
pub fn elegir<'a>(plan: &'a Plan, caidos: &[PeerId]) -> Result<&'a Respaldo, String> {
    let vivos: Vec<PeerId> = plan
        .nodos
        .iter()
        .filter_map(|n| n.direccion().ok().map(|(_, p)| p))
        .filter(|p| !caidos.contains(p))
        .collect();
    respaldo_para(plan, &vivos).ok_or_else(|| {
        let lista: Vec<String> = vivos
            .iter()
            .filter_map(|p| indice_de(plan, *p))
            .map(|i| format!("nodo {i}"))
            .collect();
        format!(
            "sin respaldo para los nodos vivos: [{}] (caidos: {})",
            lista.join(", "),
            caidos.len()
        )
    })
}

/// Que hacer con el pedido que llega (T2.15), segun que nodos no contestaron el sondeo.
#[derive(Debug)]
pub enum Decision<'a> {
    /// Todos contestaron: plan principal.
    Principal,
    /// Respaldo con los nodos que contestaron.
    Respaldo(&'a Respaldo),
    /// Sin respaldo y sin nodos marcados caidos: reabrir las conexiones con la espera de siempre (T1.9).
    Reconectar(String),
    /// 503 rapido: el principal tendria un nodo caido adentro y no hay respaldo que sirva.
    Rechazar(String),
}

/// `sin_contestar`: nodos que no contestaron el sondeo; `marcados`: los que ademas el latido
/// declaro caidos (`Red::caida`). Un nodo marcado no vuelve al plan activo sin una senal de vuelta.
pub fn decidir<'a>(plan: &'a Plan, sin_contestar: &[PeerId], marcados: &[PeerId]) -> Decision<'a> {
    if sin_contestar.is_empty() {
        return Decision::Principal;
    }
    // `elegir` solo falla si todo respaldo (tambien el activo) tiene algun nodo sin contestar.
    match elegir(plan, sin_contestar) {
        Ok(r) => Decision::Respaldo(r),
        Err(e) if marcados.is_empty() && plan.respaldos.is_empty() => Decision::Reconectar(e),
        Err(e) => Decision::Rechazar(format!(
            "{e}: se rechaza el pedido (503) en vez de volver al plan principal con un nodo caido"
        )),
    }
}
/// Lo que hay que volver a procesar: el prompt y los tokens ya generados (el ultimo todavia no
/// entro a la cache; el resultado del reproceso es el token que sigue).
pub fn armar_entrada(prompt: &[i32], generados: &[u32]) -> Vec<i32> {
    prompt
        .iter()
        .copied()
        .chain(generados.iter().map(|g| *g as i32))
        .collect()
}

pub struct Caida {
    pub peers: Vec<PeerId>,
    pub causa: String,
    pub ms_deteccion: u64,
}

/// Una fila del CSV de caidas (sin salto de linea).
#[allow(clippy::too_many_arguments)]
pub fn fila_csv(
    hora_ms: u128,
    nodo: &str,
    causa: &str,
    ms_deteccion: u64,
    ms_recarga: f64,
    ms_reproceso: f64,
    ms_primer_token: f64,
    respaldo: &str,
) -> String {
    format!(
        "{hora_ms},{nodo},{causa},{ms_deteccion},{ms_recarga:.1},{ms_reproceso:.1},{ms_primer_token:.1},{respaldo},"
    )
}

/// Fila de la vuelta al plan principal (T2.5): solo `ms_vuelta` lleva numero; el resto de las
/// medidas de una caida no aplica.
pub fn fila_vuelta(hora_ms: u128, nodo: &str, respaldo: &str, ms_vuelta: f64) -> String {
    format!("{hora_ms},{nodo},vuelta,,,,,{respaldo},{ms_vuelta:.1}")
}

/// Hora actual en ms desde la epoca.
pub fn hora_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

/// Suelta lo que haya en `slot` y RECIEN DESPUES construye el reemplazo (T2.5: con un modelo
/// grande el bloque viejo y el nuevo no entran juntos en la RAM). Si `nuevo` falla, `slot` queda vacio.
pub fn reemplazar<T, E>(
    slot: &mut Option<T>,
    nuevo: impl FnOnce() -> Result<T, E>,
) -> Result<(), E> {
    *slot = None;
    *slot = Some(nuevo()?);
    Ok(())
}

/// Agrega una fila al CSV (con encabezado si el archivo esta vacio); escribe en el momento.
pub fn agregar_fila(ruta: &Path, fila: &str) -> std::io::Result<()> {
    let nuevo = std::fs::metadata(ruta).map_or(true, |m| m.len() == 0);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ruta)?;
    if nuevo {
        writeln!(f, "{ENCABEZADO_CSV}")?;
    }
    writeln!(f, "{fila}")
}

/// Prefill por lotes de `entrada` desde la posicion 0; devuelve el token que sigue.
async fn prefill_plano(coord: &mut Coordinador<'_>, entrada: &[i32]) -> Result<u32, String> {
    let mut pos = 0u32;
    let mut token = None;
    let lotes: Vec<&[i32]> = entrada.chunks(LOTE_PREFILL).collect();
    for (i, lote) in lotes.iter().enumerate() {
        let fin = i + 1 == lotes.len();
        if let Some(t) = coord.avanzar(lote, pos, fin).await? {
            token = Some(t);
        }
        pos += u32::try_from(lote.len()).map_err(|e| e.to_string())?;
    }
    token.ok_or_else(|| "el prefill no devolvio token".to_string())
}

/// Todo lo que hace falta para pasar a un respaldo en medio de una generacion.
pub struct Recuperador<'m> {
    pub red: &'m Red,
    pub plan: &'m Plan,
    pub motor: &'m Motor,
    /// Primer bloque local del plan principal.
    pub principal: &'m Modelo,
    /// Primer bloque de un respaldo, si es otro archivo (vive lo que dure el pedido).
    pub celda: &'m OnceCell<(PathBuf, Modelo)>,
    pub hilos: u32,
    pub precargar: bool,
    pub muestreo: Option<Muestreo>,
    pub registro: Option<PathBuf>,
    /// Respaldo en uso (`None` = el plan principal).
    pub usado: Option<String>,
    /// Indices ("1;2") de los nodos del plan que faltaron al pasar al respaldo (para la fila de vuelta).
    pub faltantes: String,
}

impl<'m> Recuperador<'m> {
    /// Nodos del plan que el latido ya declaro caidos; espera un poco si todavia no hay ninguno.
    async fn detectar(&self) -> Option<Caida> {
        let limite = Instant::now() + ESPERA_DETECCION;
        loop {
            let mut peers = Vec::new();
            let mut primera = None;
            for n in &self.plan.nodos {
                let Ok((_, p)) = n.direccion() else { continue };
                if let Some(c) = self.red.caida(p) {
                    peers.push(p);
                    primera.get_or_insert(c);
                }
            }
            if let Some((causa, ms)) = primera {
                return Some(Caida {
                    peers,
                    causa: causa.to_string(),
                    ms_deteccion: ms,
                });
            }
            if Instant::now() >= limite {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Modelo del primer bloque del respaldo: el principal si es el mismo archivo.
    fn primer_bloque(&self, r: &Respaldo) -> Result<&'m Modelo, String> {
        let ruta = &r.primer_bloque.ruta;
        if *ruta == self.plan.primer_bloque.ruta {
            return Ok(self.principal);
        }
        if self.celda.get().is_none() {
            let m = self
                .motor
                .cargar_modelo_con(ruta, self.precargar)
                .map_err(|e| e.to_string())?;
            let _ = self.celda.set((ruta.clone(), m));
        }
        match self.celda.get() {
            Some((cargada, m)) if cargada == ruta => Ok(m),
            _ => Err(format!(
                "el respaldo {:?} necesita otro primer bloque ({}) y ya hay uno cargado",
                r.nombre,
                ruta.display()
            )),
        }
    }

    /// Prefill de `entrada` (prompt completo); si falla la red, pasa al respaldo y reprocesa.
    pub async fn prefill(
        &mut self,
        coord: &mut Coordinador<'m>,
        resto: &mut Vec<Conexion>,
        entrada: &[i32],
    ) -> Result<u32, String> {
        match prefill_plano(coord, entrada).await {
            Ok(t) => Ok(t),
            Err(e) => self.recuperar(coord, resto, e, entrada).await,
        }
    }

    /// Un paso de decodificacion; si falla la red, pasa al respaldo y reprocesa `entrada()`
    /// (prompt + tokens generados, incluido `id`) para devolver el token que sigue.
    pub async fn decodificar(
        &mut self,
        coord: &mut Coordinador<'m>,
        resto: &mut Vec<Conexion>,
        id: i32,
        pos: u32,
        entrada: impl FnOnce() -> Vec<i32>,
    ) -> Result<u32, String> {
        match coord.avanzar(&[id], pos, true).await {
            Ok(Some(t)) => Ok(t),
            Ok(None) => Err("el ultimo paso no devolvio token".into()),
            Err(e) => self.recuperar(coord, resto, e, &entrada()).await,
        }
    }

    /// Pasa al respaldo `r`: suelta el bloque local viejo (`bloque`), carga el del respaldo,
    /// reasigna los bloques de sus nodos y abre sesiones nuevas. Devuelve las conexiones (la
    /// primera es la del nodo 0 del respaldo), la sesion y los ms que llevo.
    pub async fn armar(
        &mut self,
        r: &Respaldo,
        bloque: &mut Option<SesionBloque<'m>>,
    ) -> Result<(Vec<Conexion>, Vec<u8>, f64), String> {
        let t_recarga = Instant::now();
        reemplazar(bloque, || {
            let primero = self.primer_bloque(r)?;
            if primero.info().capas != r.primer_bloque.hasta + 1 {
                return Err(format!(
                    "el primer bloque del respaldo {:?} no tiene las capas que dice el plan",
                    r.nombre
                ));
            }
            primero
                .abrir_bloque(self.motor, self.plan.contexto_max, self.hilos, false)
                .map_err(|e| e.to_string())
        })?;
        let mut conns = Vec::new();
        for i in 0..r.nodos.len() {
            conns.push(
                conectar_en(self.red, &r.nodos, self.plan.contexto_max, i, true)
                    .await
                    .map_err(|e| {
                        format!(
                            "{} (al pasar al respaldo): {e}",
                            nombre_de(&r.nodos, i, false)
                        )
                    })?
                    .0,
            );
        }
        let sesion = id_de_sesion();
        abrir_sesiones(&mut conns, &sesion, self.muestreo.clone()).await?;
        self.usado = Some(r.nombre.clone());
        Ok((conns, sesion, t_recarga.elapsed().as_secs_f64() * 1000.0))
    }

    /// T3.15: sin respaldo, espera (hasta `plazo_vuelta()`) a que los nodos caidos vuelvan, abre sesiones
    /// nuevas en todos y reprocesa `entrada` (prompt + tokens ya generados): el nodo reiniciado perdio su KV
    /// y los tokens ya emitidos al cliente no se repiten. Devuelve el token que sigue.
    async fn reconstruir_principal(
        &mut self,
        coord: &mut Coordinador<'m>,
        resto: &mut Vec<Conexion>,
        caida: &Caida,
        entrada: &[i32],
    ) -> Result<u32, String> {
        let t0 = Instant::now();
        eprintln!(
            "el nodo se desconecto ({}, {} ms sin latido) y no hay respaldo; reintentando: se espera su vuelta y se reconstruye la sesion",
            caida.causa, caida.ms_deteccion
        );
        resto.clear();
        reemplazar(&mut coord.bloque, || {
            self.principal
                .abrir_bloque(self.motor, self.plan.contexto_max, self.hilos, false)
                .map_err(|e| e.to_string())
        })?;
        let plazo = plazo_vuelta();
        let limite = t0 + plazo;
        let mut conns = Vec::new();
        for i in 0..self.plan.nodos.len() {
            let mut espera = ESPERA_VUELTA_INICIAL;
            loop {
                let intento = tokio::time::timeout(
                    limite
                        .saturating_duration_since(Instant::now())
                        .max(Duration::from_secs(1)),
                    conectar_en(self.red, &self.plan.nodos, self.plan.contexto_max, i, true),
                )
                .await
                .unwrap_or_else(|_| Err("sin respuesta en el plazo".into()));
                match intento {
                    Ok((c, _)) => {
                        conns.push(c);
                        break;
                    }
                    Err(e) if Instant::now() >= limite => {
                        return Err(format!(
                            "el nodo {} no volvio a tiempo (en {} s): {e}",
                            nombre_de(&self.plan.nodos, i, false),
                            plazo.as_secs()
                        ));
                    }
                    Err(e) => {
                        eprintln!(
                            "el nodo {} se desconecto; reintentando ({} s de {} s): {e}",
                            nombre_de(&self.plan.nodos, i, false),
                            t0.elapsed().as_secs(),
                            plazo.as_secs()
                        );
                        tokio::time::sleep(
                            espera.min(limite.saturating_duration_since(Instant::now())),
                        )
                        .await;
                        espera = (espera * 2).min(ESPERA_VUELTA_MAX);
                    }
                }
            }
        }
        let sesion = id_de_sesion();
        abrir_sesiones(&mut conns, &sesion, self.muestreo.clone()).await?;
        coord.conn = Some(conns.remove(0));
        coord.sesion = sesion;
        coord.paso = 0;
        *resto = conns;
        let token = prefill_plano(coord, entrada).await?;
        eprintln!(
            "reconstruccion: sesion rehecha con {} tokens en {:.1} s",
            entrada.len(),
            t0.elapsed().as_secs_f64()
        );
        Ok(token)
    }

    async fn recuperar(
        &mut self,
        coord: &mut Coordinador<'m>,
        resto: &mut Vec<Conexion>,
        mut error: String,
        entrada: &[i32],
    ) -> Result<u32, String> {
        loop {
            let t0 = Instant::now();
            let Some(caida) = self.detectar().await else {
                return Err(error);
            };
            let r = match elegir(self.plan, &caida.peers) {
                Ok(r) => r,
                // T3.15: sin respaldos se espera a que el nodo vuelva y se reconstruye su sesion.
                Err(_) if self.plan.respaldos.is_empty() => {
                    return self
                        .reconstruir_principal(coord, resto, &caida, entrada)
                        .await;
                }
                Err(e) => return Err(format!("{e}; error: {error}")),
            };
            if self.usado.as_deref() == Some(r.nombre.as_str()) {
                return Err(error);
            }
            let indices: Vec<String> = caida
                .peers
                .iter()
                .filter_map(|p| indice_de(self.plan, *p))
                .map(|i| i.to_string())
                .collect();
            let nodo = indices.join(";");
            eprintln!(
                "nodo(s) {nodo} caido(s) ({}, {} ms sin latido): paso al respaldo {:?}",
                caida.causa, caida.ms_deteccion, r.nombre
            );

            // Se sueltan las conexiones viejas: cada nodo libera sus sesiones al cerrarse.
            resto.clear();
            let (mut conns, sesion, ms_recarga) = self.armar(r, &mut coord.bloque).await?;
            coord.conn = Some(conns.remove(0));
            coord.sesion = sesion;
            coord.paso = 0;
            *resto = conns;
            self.faltantes.clone_from(&nodo);

            let t_rep = Instant::now();
            match prefill_plano(coord, entrada).await {
                Ok(token) => {
                    let ms_reproceso = t_rep.elapsed().as_secs_f64() * 1000.0;
                    let ms_primer = t0.elapsed().as_secs_f64() * 1000.0;
                    let fila = fila_csv(
                        hora_ms(),
                        &nodo,
                        &caida.causa,
                        caida.ms_deteccion,
                        ms_recarga,
                        ms_reproceso,
                        ms_primer,
                        &r.nombre,
                    );
                    eprintln!("caida: {ENCABEZADO_CSV}\ncaida: {fila}");
                    if let Some(ruta) = &self.registro
                        && let Err(e) = agregar_fila(ruta, &fila)
                    {
                        eprintln!("no se pudo escribir {}: {e}", ruta.display());
                    }
                    return Ok(token);
                }
                Err(e) => error = e,
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn nodo_t(p: &PeerId, d: u32, h: u32) -> String {
        format!(
            "multiaddr = \"/ip4/127.0.0.1/tcp/4001/p2p/{p}\"\nruta = \"x.gguf\"\ndesde = {d}\nhasta = {h}\nsha256 = \"{}\"\n",
            "ab".repeat(32)
        )
    }

    // Principal: primer bloque 0..=7, A 8..=15, B 16..=23; respaldos "sin-b" (A) y "sin-a" (B).
    fn plan(a: &PeerId, b: &PeerId) -> Plan {
        let t = format!(
            "modelo = \"m.gguf\"\n[primer_bloque]\nruta = \"a.gguf\"\nhasta = 7\n[[nodos]]\n{}[[nodos]]\n{}\
             [[respaldos]]\nnombre = \"sin-b\"\n[respaldos.primer_bloque]\nruta = \"p.gguf\"\nhasta = 11\n[[respaldos.nodos]]\n{}\
             [[respaldos]]\nnombre = \"sin-a\"\n[respaldos.primer_bloque]\nruta = \"p.gguf\"\nhasta = 11\n[[respaldos.nodos]]\n{}",
            nodo_t(a, 8, 15),
            nodo_t(b, 16, 23),
            nodo_t(a, 12, 23),
            nodo_t(b, 12, 23),
        );
        Plan::desde_texto(&t).unwrap()
    }

    #[test]
    fn mapea_peer_a_indice() {
        let (a, b, c) = (PeerId::random(), PeerId::random(), PeerId::random());
        let p = plan(&a, &b);
        assert_eq!(indice_de(&p, a), Some(0));
        assert_eq!(indice_de(&p, b), Some(1));
        assert_eq!(indice_de(&p, c), None);
    }

    #[test]
    fn elige_el_respaldo_de_los_vivos() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let p = plan(&a, &b);
        assert_eq!(elegir(&p, &[b]).unwrap().nombre, "sin-b");
        assert_eq!(elegir(&p, &[a]).unwrap().nombre, "sin-a");
    }

    #[test]
    fn sin_respaldo_para_los_vivos_da_error_claro() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let p = plan(&a, &b);
        let e = elegir(&p, &[a, b]).unwrap_err();
        assert!(e.starts_with("sin respaldo para los nodos vivos"), "{e}");
        // Un plan sin respaldos tampoco tiene a donde pasar.
        let mut sin = plan(&a, &b);
        sin.respaldos.clear();
        assert!(elegir(&sin, &[b]).is_err());
    }

    #[test]
    fn rep1_con_dos_sin_contestar_y_uno_marcado_no_vuelve_al_principal() {
        let (a, b) = (PeerId::random(), PeerId::random());
        let p = plan(&a, &b);
        // Solo el caido de verdad: sigue en el respaldo con el otro.
        assert!(matches!(
            decidir(&p, &[a], &[a]),
            Decision::Respaldo(r) if r.nombre == "sin-a"
        ));
        // Rep 1 de T2.14: ademas B con latido viejo no contesto. Antes: Reconectar (50 s y 503).
        assert!(matches!(decidir(&p, &[a, b], &[a]), Decision::Rechazar(_)));
        assert!(matches!(
            decidir(&p, &[a, b], &[a, b]),
            Decision::Rechazar(_)
        ));
        // Todos contestan: principal.
        assert!(matches!(decidir(&p, &[], &[]), Decision::Principal));
        // Sin respaldos y sin marcados: se reintenta la conexion (T1.9); con un marcado, 503 rapido.
        let mut sin = plan(&a, &b);
        sin.respaldos.clear();
        assert!(matches!(decidir(&sin, &[b], &[]), Decision::Reconectar(_)));
        assert!(matches!(decidir(&sin, &[b], &[b]), Decision::Rechazar(_)));
    }
    #[test]
    fn la_entrada_es_prompt_mas_generados() {
        assert_eq!(armar_entrada(&[1, 2, 3], &[10, 11]), vec![1, 2, 3, 10, 11]);
        assert_eq!(armar_entrada(&[1, 2, 3], &[]), vec![1, 2, 3]);
    }

    #[test]
    fn la_fila_de_vuelta_tiene_las_mismas_columnas_y_ms_vuelta() {
        let v = fila_vuelta(7, "1", "sin-b", 1234.56);
        let c = fila_csv(5, "1", "ConexionCerrada", 12, 100.0, 50.5, 160.0, "sin-b");
        assert_eq!(v.split(',').count(), ENCABEZADO_CSV.split(',').count());
        assert_eq!(c.split(',').count(), ENCABEZADO_CSV.split(',').count());
        assert_eq!(v, "7,1,vuelta,,,,,sin-b,1234.6");
    }

    /// Anota en un registro compartido cuando se suelta o se construye algo.
    struct Marca(
        &'static str,
        std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    );
    impl Drop for Marca {
        fn drop(&mut self) {
            self.1.borrow_mut().push(self.0);
        }
    }

    #[test]
    fn el_bloque_viejo_se_suelta_antes_de_cargar_el_nuevo() {
        let reg = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut slot = Some(Marca("suelta viejo", reg.clone()));
        let r2 = reg.clone();
        reemplazar(&mut slot, || {
            r2.borrow_mut().push("carga nuevo");
            Ok::<_, String>(Marca("suelta nuevo", r2.clone()))
        })
        .unwrap();
        assert_eq!(*reg.borrow(), vec!["suelta viejo", "carga nuevo"]);
        // Si la carga falla, el viejo ya no esta y el slot queda vacio.
        let r3 = reg.clone();
        assert!(reemplazar(&mut slot, || Err::<Marca, _>("sin RAM")).is_err());
        assert!(slot.is_none());
        assert_eq!(r3.borrow().last(), Some(&"suelta nuevo"));
    }

    #[test]
    fn el_csv_lleva_encabezado_una_sola_vez() {
        let dir = std::env::temp_dir().join(format!("dei-t24-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("caidas.csv");
        let _ = std::fs::remove_file(&ruta);
        let f = fila_csv(5, "1", "ConexionCerrada", 12, 100.0, 50.5, 160.0, "sin-b");
        agregar_fila(&ruta, &f).unwrap();
        agregar_fila(&ruta, &f).unwrap();
        let t = std::fs::read_to_string(&ruta).unwrap();
        let lineas: Vec<&str> = t.lines().collect();
        assert_eq!(lineas.len(), 3);
        assert_eq!(lineas[0], ENCABEZADO_CSV);
        assert_eq!(lineas[1], "5,1,ConexionCerrada,12,100.0,50.5,160.0,sin-b,");
        assert_eq!(
            lineas[0].split(',').count(),
            lineas[1].split(',').count(),
            "columnas"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
