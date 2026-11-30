// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei estimar` (T1.12b): tok/s de cada equipo solo y repartido en dos, y la recomendacion.
//!
//! Cuenta: ms/token de un bloque = bytes activos del bloque / (GB/s del equipo x eficiencia del
//! regimen); el repartido suma los dos bloques y, por enlace, la latencia por mensaje + `SALTO_MS`.
//! Las constantes se calibraron con los casos marcados "ajuste" en `docs/reportes/T1.12b.md`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::simulador::gguf::{self, Costos};

// ---------------------------------------------------------------- constantes calibradas
// Cada una con su fuente (los casos de ajuste estan en el reporte T1.12b; el resto valida).

/// Eficiencia por defecto de un equipo sin campo `eficiencia` (T1.24b: la eficiencia es del equipo; con este
/// valor el estimador avisa "sin calibrar"). Bloque que cabe en la RAM libre (precarga), calibrada con la PC
/// (T1.24, `scripts/validar-t124.py`):
/// mediana de las tres series de regimen (token >= 200) de los `calculo paso` de la PC, T1.20 (nodo
/// 30-47, 512 tokens) y T1.23 (coordinador 0-17, 512 tokens; nodo 30-47, 256 tokens), contra la base
/// de T1.12b (eficiencia 1,00, que daba 52,6 y 40,5 ms contra 59,5-61 y 45-49 medidos).
/// shortcut: una sola maquina fija la constante; recalibrar cuando haya otra con bloque que cabe.
pub const EFIC_CABE: f64 = 0.8567;
/// Residente/RAM libre a partir del cual el mmap deja de ser "casi entra".
pub const LIMITE_MMAP: f64 = 1.3;
/// Con disco NVMe/SSD y residente/RAM > 1,3: recta por dos puntos de ajuste, Q4 sola en MELINA
/// (r = 1,39; DEI / techo = 0,88) y Q6 sola (r = 1,89; 0,45) (T1.12a, `T1.5b-crudos` t15b y t15c).
/// Q5 (r = 1,63; 1,01) queda para validar. Sin dato de SSD: se usa lo mismo que NVMe.
const PUNTO_BAJO: (f64, f64) = (1.39, 0.88);
const PUNTO_ALTO: (f64, f64) = (1.89, 0.45);
/// Piso de la recta (sin dato mas alla de r = 1,9): shortcut, subirlo cuando haya medidas.
const EFIC_PISO: f64 = 0.20;
/// Disco mecanico con bloque que no entra: ~1 tok/s para el modelo entero (spec T1.12b: "se
/// derrumba (~1 tok/s)"; T1.5 con la principal). Se reparte por bytes activos.
pub const HDD_TOK_S: f64 = 1.0;
/// Costo de un salto de red por nodo extra en LAN (T1.8: 3,0 ms medidos con 2 nodos extra, loopback).
pub const SALTO_MS: f64 = 3.0;

/// ms extra por token de contexto (T1.24): `K_CONTEXTO_MS * posicion`, 0 en la posicion 0. Pendiente comun
/// por minimos cuadrados (token >= 200) de las series de la PC con precarga y de MELINA con mmap de
/// T1.20 y T1.23. Con k por regimen (precarga +0,012 / mmap -0,008) la validacion cruzada no mejora.
/// shortcut: la pendiente de MELINA es negativa (cola del arranque, no contexto) y baja el k comun;
/// separarlas cuando haya una serie de MELINA ya estabilizada.
pub const K_CONTEXTO_MS: f64 = 0.00279;
/// Posicion con que se informa el regimen: centro de los tokens 385-512 de las validaciones (T1.20, T1.23).
pub const POS_REGIMEN: f64 = 448.0;

/// Rol del equipo en la cadena: el que coordina (primer bloque) o un nodo (T1.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Rol {
    Coordinador,
    Nodo,
}

/// Exceso de ms por token al arrancar un bloque con mmap: `a * exp(-t / tau)` sobre el regimen.
/// La forma es la de T1.21; la amplitud se calibra por rol con su punto medido (sin escala por GB).
/// Coordinador: T1.20 (bloque 0-29, 15,4 GB, 6,1 s) y T1.23 caso 2 (mismo bloque), promedio de las dos.
pub const ARRANQUE_A_COORD_MS: f64 = 105.29;
/// Nodo: T1.23 caso 1 (MELINA 18-47, 15,9 GB), ~2,95 s por proceso. Un solo punto.
/// shortcut: un punto por rol; falta separar el efecto de los GB del de que expertos se activan.
pub const ARRANQUE_A_NODO_MS: f64 = 57.31;
/// Constante de decaimiento del arranque, en tokens (T1.20).
pub const ARRANQUE_TAU_TOK: f64 = 52.0;

fn arranque_a(rol: Rol) -> f64 {
    match rol {
        Rol::Coordinador => ARRANQUE_A_COORD_MS,
        Rol::Nodo => ARRANQUE_A_NODO_MS,
    }
}

/// ms extra por el contexto en la posicion `pos` (0 en la posicion 0).
pub fn ms_contexto(pos: f64) -> f64 {
    K_CONTEXTO_MS * pos
}

/// Segundos extra de arranque de un bloque con mmap (integral de la curva). 0 sin mmap.
pub fn arranque_s(rol: Rol, mmap: bool) -> f64 {
    if !mmap {
        return 0.0;
    }
    let q = (-1.0 / ARRANQUE_TAU_TOK).exp();
    arranque_a(rol) * q / (1.0 - q) / 1000.0
}

/// ms por token en regimen de un bloque de base `base_ms` (la que da `ms_bloque`, posicion 0).
fn regimen_ms(base_ms: f64) -> f64 {
    base_ms + ms_contexto(POS_REGIMEN)
}

/// ms por token medios de los primeros `n` tokens (n = 0 da el regimen). Tiende al regimen con n grande.
pub fn ms_primeros(base_ms: f64, rol: Rol, mmap: bool, n: u32) -> f64 {
    if n == 0 {
        return regimen_ms(base_ms);
    }
    let nf = f64::from(n);
    let contexto = base_ms + ms_contexto((nf + 1.0) / 2.0); // media de k*t, t = 1..n
    if !mmap {
        return contexto;
    }
    let q = (-1.0 / ARRANQUE_TAU_TOK).exp();
    let suma = q * (1.0 - q.powf(nf)) / (1.0 - q); // sum_{t=1..n} q^t
    contexto + arranque_a(rol) * suma / nf
}

/// Eficiencia (fraccion del techo) de un bloque con residente/RAM libre = `r` y disco `disco`, de un equipo
/// con eficiencia `efic` (T1.24b: propia del equipo) y `factor_mmap` (<= 1, penalizacion relativa por
/// paginar: solo con 1 < r <= `LIMITE_MMAP`). La recta de r > 1,3 es absoluta (ajuste de MELINA, T1.12a).
/// `None` = HDD sin que entre: no hay eficiencia, el tiempo sale de `HDD_TOK_S`.
pub fn eficiencia(r: f64, disco: &str, efic: f64, factor_mmap: f64) -> Option<f64> {
    if r <= 1.0 {
        Some(efic)
    } else if r <= LIMITE_MMAP {
        Some(efic * factor_mmap)
    } else if disco == "HDD" {
        None
    } else {
        let (x0, y0) = PUNTO_BAJO;
        let (x1, y1) = PUNTO_ALTO;
        let y = y0 + (r - x0) * (y1 - y0) / (x1 - x0);
        Some(y.clamp(EFIC_PISO, y0))
    }
}

// ---------------------------------------------------------------- entrada

/// Lo que se usa del JSON de `dei equipo medir` (el resto se ignora).
#[derive(Debug, Clone, Deserialize)]
pub struct EquipoMedido {
    pub equipo: String,
    pub ram_libre_bytes: Option<u64>,
    pub memoria_gb_s_n_hilos: f64,
    pub disco: Option<DiscoMin>,
    /// Eficiencia del equipo con el bloque en RAM (fraccion del techo), calibrada con sus `calculo paso`
    /// de regimen (T1.24b). Si falta: `EFIC_CABE` y una advertencia "sin calibrar".
    #[serde(default)]
    pub eficiencia: Option<f64>,
    /// Penalizacion relativa al equipo por paginar con mmap (0 < f <= 1). Si falta: 1 (sin penalizacion).
    #[serde(default)]
    pub factor_mmap: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DiscoMin {
    pub clase: String,
}

impl EquipoMedido {
    fn ram(&self) -> Result<f64, String> {
        self.ram_libre_bytes
            .map(|b| b as f64)
            .ok_or_else(|| format!("{}: falta ram_libre_bytes (null en el JSON)", self.equipo))
    }
    fn efic(&self) -> f64 {
        self.eficiencia.unwrap_or(EFIC_CABE)
    }
    fn factor_mmap(&self) -> f64 {
        self.factor_mmap.unwrap_or(1.0)
    }
    /// Rechaza valores fuera de rango del JSON (entrada externa).
    fn validar(&self) -> Result<(), String> {
        if !self.efic().is_finite() || self.efic() <= 0.0 || self.efic() > 1.5 {
            return Err(format!("{}: eficiencia fuera de (0; 1,5]", self.equipo));
        }
        if !self.factor_mmap().is_finite() || self.factor_mmap() <= 0.0 || self.factor_mmap() > 1.0
        {
            return Err(format!("{}: factor_mmap fuera de (0; 1]", self.equipo));
        }
        Ok(())
    }
    /// Advertencia si el equipo no trae `eficiencia` propia.
    fn advertencia(&self) -> Option<String> {
        self.eficiencia.is_none().then(|| {
            format!(
                "{}: eficiencia sin calibrar (se usa el valor global {EFIC_CABE})",
                self.equipo
            )
        })
    }
    fn clase_disco(&self) -> &str {
        // Sin disco medido se asume NVMe: lo optimista se avisa en el informe.
        self.disco.as_ref().map_or("NVMe", |d| d.clase.as_str())
    }
}

/// Perfil del modelo: costos por capa, k y e (para los bytes activos).
pub struct Modelo {
    pub costos: Costos,
    pub k: u32,
    pub e: u32,
}

pub fn leer_modelo(ruta: &Path) -> Result<Modelo, String> {
    let (tensores, enteros) = gguf::leer_cabecera(ruta)?;
    let costos = gguf::costos_de_tensores(&tensores)?;
    let e = tensores
        .iter()
        .find(|t| t.nombre.contains("ffn_down_exps"))
        .and_then(|t| t.dims.last().copied())
        .ok_or("el GGUF no tiene tensores de expertos (ffn_down_exps)")?;
    let k = enteros
        .iter()
        .find(|(c, _)| c.ends_with(".expert_used_count"))
        .map(|(_, v)| *v)
        .ok_or("el GGUF no declara expert_used_count")?;
    Ok(Modelo {
        costos,
        k: u32::try_from(k).map_err(|x| x.to_string())?,
        e: u32::try_from(e).map_err(|x| x.to_string())?,
    })
}

// ---------------------------------------------------------------- cuenta

/// (bytes activos por token, bytes residentes) del bloque de capas `[ini, fin)`; la cabeza (salida
/// y normas finales) va con el ultimo bloque y el embedding con el primero.
pub fn bytes_bloque(m: &Modelo, ini: usize, fin: usize) -> (f64, f64) {
    let f = f64::from(m.k) / f64::from(m.e);
    let (mut act, mut res) = (0.0, 0.0);
    for l in &m.costos.capas[ini..fin] {
        let fijo = l.atencion.bytes + l.router.bytes + l.fijo.bytes + l.otros.bytes;
        act += fijo + f * l.expertos.bytes;
        res += fijo + l.expertos.bytes;
    }
    if ini == 0 {
        res += m.costos.embedding.bytes;
    }
    if fin == m.costos.capas.len() {
        let cab = m.costos.salida.bytes + m.costos.otros.bytes;
        act += cab;
        res += cab;
    }
    (act, res)
}

/// ms/token de un bloque en un equipo. `total_act` = bytes activos del modelo entero (para HDD).
fn ms_bloque(eq: &EquipoMedido, act: f64, res: f64, total_act: f64) -> Result<f64, String> {
    let r = res / eq.ram()?;
    Ok(
        match eficiencia(r, eq.clase_disco(), eq.efic(), eq.factor_mmap()) {
            Some(e) => act / (eq.memoria_gb_s_n_hilos * 1e9 * e) * 1000.0,
            None => act / total_act * 1000.0 / HDD_TOK_S,
        },
    )
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Solo {
    pub equipo: String,
    pub techo_tok_s: f64,
    pub residente_sobre_ram: f64,
    /// Regimen (tokens tardios).
    pub tok_s: f64,
    /// Segundos extra de arranque (0 si el modelo no va con mmap).
    pub arranque_s: f64,
    /// tok/s medios de los primeros `primeros_n` tokens.
    pub tok_s_primeros_n: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Repartido {
    /// Ultima capa (0-based, inclusive) del primer equipo.
    pub corte: usize,
    pub ms_primero: f64,
    pub ms_segundo: f64,
    pub ms_red: f64,
    /// Regimen (tokens tardios).
    pub tok_s: f64,
    /// Segundos extra de arranque del primer bloque (el coordinador, si va con mmap).
    pub arranque_s: f64,
    /// Segundos extra de arranque del segundo bloque (el nodo, si va con mmap; T1.24).
    pub arranque_nodo_s: f64,
    /// tok/s medios de los primeros `primeros_n` tokens.
    pub tok_s_primeros_n: f64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Estimacion {
    pub solo: Vec<Solo>,
    pub repartido: Option<Repartido>,
    pub recomendacion: String,
    /// Equipos sin `eficiencia` propia (T1.24b); se omite si no hay.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub advertencias: Vec<String>,
}

/// El arranque solo esta medido para el mmap "casi entra" (1 < r <= `LIMITE_MMAP`, T1.20 y T1.23).
fn con_mmap(r: f64) -> bool {
    r > 1.0 && r <= LIMITE_MMAP
}

pub fn solo(m: &Modelo, eq: &EquipoMedido, primeros_n: u32) -> Result<Solo, String> {
    let n = m.costos.capas.len();
    let (act, res) = bytes_bloque(m, 0, n);
    let ms = ms_bloque(eq, act, res, act)?;
    let r = res / eq.ram()?;
    let mmap = con_mmap(r);
    Ok(Solo {
        equipo: eq.equipo.clone(),
        techo_tok_s: eq.memoria_gb_s_n_hilos * 1e9 / act,
        residente_sobre_ram: r,
        tok_s: 1000.0 / regimen_ms(ms),
        arranque_s: arranque_s(Rol::Coordinador, mmap),
        tok_s_primeros_n: 1000.0 / ms_primeros(ms, Rol::Coordinador, mmap, primeros_n),
    })
}

/// Repartido en cadena `a` (capas `0..=corte`) -> `b`; `latencia_ms` = latencia por mensaje del enlace.
pub fn repartido(
    m: &Modelo,
    a: &EquipoMedido,
    b: &EquipoMedido,
    corte: usize,
    latencia_ms: f64,
    primeros_n: u32,
) -> Result<Repartido, String> {
    let n = m.costos.capas.len();
    if corte + 1 >= n {
        return Err(format!("corte {corte} fuera de rango (hay {n} capas)"));
    }
    let total_act = bytes_bloque(m, 0, n).0;
    let (a1, r1) = bytes_bloque(m, 0, corte + 1);
    let (a2, r2) = bytes_bloque(m, corte + 1, n);
    let base1 = ms_bloque(a, a1, r1, total_act)?;
    let base2 = ms_bloque(b, a2, r2, total_act)?;
    let ms_red = latencia_ms + SALTO_MS;
    let (mmap1, mmap2) = (con_mmap(r1 / a.ram()?), con_mmap(r2 / b.ram()?));
    let primero_n = ms_primeros(base1, Rol::Coordinador, mmap1, primeros_n);
    let segundo_n = ms_primeros(base2, Rol::Nodo, mmap2, primeros_n);
    let (ms_primero, ms_segundo) = (regimen_ms(base1), regimen_ms(base2));
    Ok(Repartido {
        corte,
        ms_primero,
        ms_segundo,
        ms_red,
        tok_s: 1000.0 / (ms_primero + ms_segundo + ms_red),
        arranque_s: arranque_s(Rol::Coordinador, mmap1),
        arranque_nodo_s: arranque_s(Rol::Nodo, mmap2),
        tok_s_primeros_n: 1000.0 / (primero_n + segundo_n + ms_red),
    })
}

// ---------------------------------------------------------------- comparar repartos (T1.24)

#[derive(Debug, Serialize, PartialEq)]
pub struct FilaReparto {
    /// 1 = el de mayor tok/s en regimen.
    pub puesto: usize,
    pub coordina: String,
    pub nodo: String,
    /// Capas del coordinador, `0-17`; el nodo lleva el resto y la cabeza de salida.
    pub capas_coordinador: String,
    pub capas_nodo: String,
    #[serde(flatten)]
    pub reparto: Repartido,
    /// `mejor-1`, `mejor-2` y `referencia` (el corte pedido con `--marcar-corte`, coordinando el primer equipo).
    pub marcas: Vec<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Repartos {
    pub latencia_ms: f64,
    pub primeros_n: u32,
    /// Equipos sin `eficiencia` propia (T1.24b); se omite si no hay.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub advertencias: Vec<String>,
    /// Ordenados por tok/s en regimen, de mayor a menor.
    pub repartos: Vec<FilaReparto>,
}

/// Todos los cortes cada 2 capas y las dos asignaciones de roles (el primer bloque lo coordina; la cabeza
/// de salida va en el ultimo). `marcar_corte` = corte de referencia con el primer equipo coordinando.
pub fn repartos(
    m: &Modelo,
    a: &EquipoMedido,
    b: &EquipoMedido,
    latencia_ms: f64,
    primeros_n: u32,
    marcar_corte: Option<usize>,
) -> Result<Repartos, String> {
    let n = m.costos.capas.len();
    let mut filas = Vec::new();
    for (coord, nodo) in [(a, b), (b, a)] {
        for corte in (1..n.saturating_sub(1)).step_by(2) {
            let reparto = repartido(m, coord, nodo, corte, latencia_ms, primeros_n)?;
            let referencia = marcar_corte == Some(corte) && coord.equipo == a.equipo;
            filas.push(FilaReparto {
                puesto: 0,
                coordina: coord.equipo.clone(),
                nodo: nodo.equipo.clone(),
                capas_coordinador: format!("0-{corte}"),
                capas_nodo: format!("{}-{}", corte + 1, n - 1),
                reparto,
                marcas: if referencia {
                    vec!["referencia".into()]
                } else {
                    vec![]
                },
            });
        }
    }
    filas.sort_by(|x, y| y.reparto.tok_s.total_cmp(&x.reparto.tok_s));
    for (i, f) in filas.iter_mut().enumerate() {
        f.puesto = i + 1;
        if i < 2 {
            f.marcas.insert(0, format!("mejor-{}", i + 1));
        }
    }
    Ok(Repartos {
        latencia_ms,
        primeros_n,
        advertencias: [a, b].iter().filter_map(|e| e.advertencia()).collect(),
        repartos: filas,
    })
}

/// Estima solos y, con exactamente 2 equipos, el repartido (corte dado o el mejor).
pub fn estimar(
    m: &Modelo,
    equipos: &[EquipoMedido],
    latencia_ms: f64,
    corte: Option<usize>,
    primeros_n: u32,
) -> Result<Estimacion, String> {
    if equipos.is_empty() || equipos.len() > 2 {
        return Err("hacen falta 1 o 2 equipos (el repartido es de a 2 por ahora)".into());
    }
    let solos = equipos
        .iter()
        .map(|e| solo(m, e, primeros_n))
        .collect::<Result<Vec<_>, _>>()?;
    let rep = if let [a, b] = equipos {
        let n = m.costos.capas.len();
        let cortes: Vec<usize> = corte.map_or_else(|| (0..n - 1).collect(), |k| vec![k]);
        let mut mejor: Option<Repartido> = None;
        for k in cortes {
            let r = repartido(m, a, b, k, latencia_ms, primeros_n)?;
            if mejor.as_ref().is_none_or(|x| r.tok_s > x.tok_s) {
                mejor = Some(r);
            }
        }
        mejor
    } else {
        None
    };
    let (i, mejor_solo) = solos
        .iter()
        .enumerate()
        .max_by(|x, y| x.1.tok_s.total_cmp(&y.1.tok_s))
        .map(|(i, s)| (i, s.tok_s))
        .ok_or("sin equipos")?;
    let recomendacion = match &rep {
        Some(r) if r.tok_s > mejor_solo => format!(
            "reparti con corte {} ({:.2} tok/s contra {:.2} del mejor solo)",
            r.corte, r.tok_s, mejor_solo
        ),
        _ => format!(
            "servi local en {} ({:.2} tok/s)",
            solos[i].equipo, mejor_solo
        ),
    };
    Ok(Estimacion {
        advertencias: equipos.iter().filter_map(|e| e.advertencia()).collect(),
        solo: solos,
        repartido: rep,
        recomendacion,
    })
}

// ---------------------------------------------------------------- comando

pub fn ejecutar(
    modelo: &Path,
    equipos: &[std::path::PathBuf],
    latencia_ms: f64,
    corte: Option<usize>,
    primeros_n: u32,
    ver_repartos: bool,
    marcar_corte: Option<usize>,
) -> Result<(), String> {
    let m = leer_modelo(modelo)?;
    let eqs: Vec<EquipoMedido> = equipos
        .iter()
        .map(|p| {
            let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str::<EquipoMedido>(&t).map_err(|e| format!("{}: {e}", p.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    eqs.iter().try_for_each(EquipoMedido::validar)?;
    let salida = if ver_repartos {
        let [a, b] = eqs.as_slice() else {
            return Err("--repartos necesita exactamente 2 --equipo".into());
        };
        serde_json::to_string_pretty(&repartos(&m, a, b, latencia_ms, primeros_n, marcar_corte)?)
    } else {
        serde_json::to_string_pretty(&estimar(&m, &eqs, latencia_ms, corte, primeros_n)?)
    };
    println!("{}", salida.map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::simulador::gguf::{CapaCosto, Parte};

    fn parte(b: f64) -> Parte {
        Parte {
            params: 0.0,
            bytes: b,
        }
    }

    /// 48 capas de 0,5 GB activos c/u (k/e = 1/4: 0,2 de atencion + 0,3 de... ver abajo).
    /// Capa: fijo 0,2 GB + expertos 1,2 GB -> activo 0,2 + 0,3 = 0,5 GB; residente 1,4 GB.
    fn modelo(escala: f64) -> Modelo {
        let capa = CapaCosto {
            atencion: parte(0.2e9 * escala),
            router: parte(0.0),
            fijo: parte(0.0),
            expertos: parte(1.2e9 * escala),
            otros: parte(0.0),
        };
        Modelo {
            costos: Costos {
                capas: vec![capa; 48],
                salida: parte(0.0),
                embedding: parte(0.0),
                otros: parte(0.0),
            },
            k: 2,
            e: 8,
        }
    }

    fn equipo(nombre: &str, gb_s: f64, ram_gb: f64, disco: &str) -> EquipoMedido {
        EquipoMedido {
            equipo: nombre.into(),
            ram_libre_bytes: Some((ram_gb * 1e9) as u64),
            memoria_gb_s_n_hilos: gb_s,
            disco: Some(DiscoMin {
                clase: disco.into(),
            }),
            eficiencia: None,
            factor_mmap: None,
        }
    }

    #[test]
    fn eficiencia_por_regimen() {
        let (e, f) = (EFIC_CABE, 1.0);
        assert!((eficiencia(0.8, "HDD", e, f).unwrap() - EFIC_CABE).abs() < 1e-9);
        assert!((eficiencia(1.2, "HDD", e, f).unwrap() - EFIC_CABE).abs() < 1e-9);
        assert_eq!(eficiencia(2.0, "HDD", e, f), None);
        assert!((eficiencia(PUNTO_BAJO.0, "NVMe", e, f).unwrap() - PUNTO_BAJO.1).abs() < 1e-9);
        assert!((eficiencia(PUNTO_ALTO.0, "NVMe", e, f).unwrap() - PUNTO_ALTO.1).abs() < 1e-9);
        assert!((eficiencia(9.0, "NVMe", e, f).unwrap() - EFIC_PISO).abs() < 1e-9);
    }

    #[test]
    fn eficiencia_propia_y_factor_mmap_solo_con_mmap() {
        // cabe: eficiencia del equipo sin factor; mmap: eficiencia x factor; r > 1,3: recta absoluta
        assert!((eficiencia(0.8, "NVMe", 0.7, 0.9).unwrap() - 0.7).abs() < 1e-9);
        assert!((eficiencia(1.2, "NVMe", 0.7, 0.9).unwrap() - 0.63).abs() < 1e-9);
        assert!((eficiencia(PUNTO_BAJO.0, "NVMe", 0.7, 0.9).unwrap() - PUNTO_BAJO.1).abs() < 1e-9);
    }

    #[test]
    fn equipo_con_y_sin_eficiencia() {
        let m = modelo(1.0);
        let sin = equipo("sin", 24.0, 100.0, "NVMe");
        let mut con = equipo("con", 24.0, 100.0, "NVMe");
        con.eficiencia = Some(0.5);
        let s0 = solo(&m, &sin, 128).unwrap();
        let s1 = solo(&m, &con, 128).unwrap();
        assert!(s1.tok_s < s0.tok_s);
        let ms = 1000.0 / 0.5 + ms_contexto(POS_REGIMEN);
        assert!((s1.tok_s - 1000.0 / ms).abs() < 1e-9);
        assert!(sin.advertencia().unwrap().contains("sin calibrar"));
        assert!(con.advertencia().is_none());
        let est = estimar(&m, &[sin, con], 1.0, None, 128).unwrap();
        assert_eq!(est.advertencias.len(), 1);
        assert!(est.advertencias[0].starts_with("sin:"));
    }

    #[test]
    fn factor_mmap_solo_se_aplica_con_mmap() {
        let m = modelo(1.0); // residente 67,2 GB
        let mut mm = equipo("a", 24.0, 60.0, "NVMe"); // r = 1,12: mmap
        let mut cabe = equipo("b", 24.0, 100.0, "NVMe");
        let (m0, c0) = (solo(&m, &mm, 128).unwrap(), solo(&m, &cabe, 128).unwrap());
        mm.factor_mmap = Some(0.8);
        cabe.factor_mmap = Some(0.8);
        assert!(solo(&m, &mm, 128).unwrap().tok_s < m0.tok_s);
        assert_eq!(solo(&m, &cabe, 128).unwrap().tok_s, c0.tok_s);
    }

    #[test]
    fn json_de_equipo_valida_rangos() {
        let mut a = equipo("a", 24.0, 100.0, "NVMe");
        a.factor_mmap = Some(1.2);
        assert!(a.validar().unwrap_err().contains("factor_mmap"));
        a.factor_mmap = Some(0.9);
        a.eficiencia = Some(0.0);
        assert!(a.validar().unwrap_err().contains("eficiencia"));
        a.eficiencia = Some(0.7);
        assert!(a.validar().is_ok());
        let j = r#"{"equipo":"x","ram_libre_bytes":1,"memoria_gb_s_n_hilos":1.0,"eficiencia":0.7}"#;
        let e: EquipoMedido = serde_json::from_str(j).unwrap();
        assert_eq!((e.eficiencia, e.factor_mmap), (Some(0.7), None));
    }

    #[test]
    fn solo_a_mano() {
        // activo por modelo: 48 x 0,5 GB = 24 GB; residente 67,2 GB; RAM 100 GB -> cabe.
        let m = modelo(1.0);
        let s = solo(&m, &equipo("a", 24.0, 100.0, "NVMe"), 128).unwrap();
        assert!((s.techo_tok_s - 1.0).abs() < 1e-9);
        // 24 GB / (24 GB/s x EFIC_CABE) = 1000 / EFIC_CABE ms, mas el contexto en regimen
        let ms = 1000.0 / EFIC_CABE + ms_contexto(POS_REGIMEN);
        assert!((s.tok_s - 1000.0 / ms).abs() < 1e-9);
    }

    #[test]
    fn q4_chico_se_sirve_local() {
        // Modelo que cabe en una maquina: repartir solo suma red.
        let m = modelo(0.1);
        let a = equipo("a", 20.0, 16.0, "NVMe");
        let b = equipo("b", 20.0, 16.0, "NVMe");
        let est = estimar(&m, &[a, b], 1.0, None, 128).unwrap();
        assert!(
            est.recomendacion.starts_with("servi local"),
            "{}",
            est.recomendacion
        );
    }

    #[test]
    fn grande_en_dos_pcs_se_reparte() {
        // 67 GB residentes: ninguna de 40 GB lo aloja (r = 1,7, ineficiente); entre dos entra.
        let m = modelo(1.0);
        let a = equipo("a", 20.0, 40.0, "NVMe");
        let b = equipo("b", 20.0, 40.0, "NVMe");
        let est = estimar(&m, &[a, b], 1.0, None, 128).unwrap();
        assert!(
            est.recomendacion.starts_with("reparti con corte"),
            "{}",
            est.recomendacion
        );
        let r = est.repartido.unwrap();
        assert!(r.tok_s > est.solo[0].tok_s);
    }

    #[test]
    fn latencia_alta_vuelve_a_local() {
        let m = modelo(1.0);
        let a = equipo("a", 20.0, 60.0, "NVMe");
        let b = equipo("b", 20.0, 60.0, "NVMe");
        let est = estimar(&m, &[a, b], 200.0, None, 128).unwrap();
        assert!(
            est.recomendacion.starts_with("servi local"),
            "{}",
            est.recomendacion
        );
    }

    #[test]
    fn hdd_sin_cache_se_derrumba() {
        let m = modelo(1.0);
        let s = solo(&m, &equipo("a", 20.0, 40.0, "HDD"), 128).unwrap();
        // HDD: 1 tok/s del modelo entero en la base; el regimen suma el contexto
        let ms = 1000.0 / HDD_TOK_S + ms_contexto(POS_REGIMEN);
        assert!((s.tok_s - 1000.0 / ms).abs() < 1e-9);
    }

    #[test]
    fn corte_fuera_de_rango_es_error() {
        let m = modelo(1.0);
        let a = equipo("a", 20.0, 40.0, "NVMe");
        assert!(repartido(&m, &a, &a, 47, 0.0, 128).is_err());
    }

    #[test]
    fn sin_ram_es_error_claro() {
        let m = modelo(1.0);
        let mut a = equipo("melina", 20.0, 40.0, "NVMe");
        a.ram_libre_bytes = None;
        assert!(solo(&m, &a, 128).unwrap_err().contains("ram_libre_bytes"));
    }

    use Rol::{Coordinador, Nodo};

    #[test]
    fn arranque_cero_tokens_es_el_regimen() {
        assert!((ms_primeros(71.5, Coordinador, true, 0) - regimen_ms(71.5)).abs() < 1e-9);
    }

    #[test]
    fn arranque_con_n_grande_tiende_al_regimen_con_su_contexto() {
        // sin arranque residual: solo queda la media del contexto, k * (n + 1) / 2
        let n = 1_000_000;
        let esperado = 71.5 + ms_contexto((f64::from(n) + 1.0) / 2.0);
        assert!((ms_primeros(71.5, Coordinador, true, n) - esperado).abs() < 0.01);
    }

    #[test]
    fn arranque_sin_mmap_es_cero() {
        assert_eq!(arranque_s(Coordinador, false), 0.0);
        assert_eq!(arranque_s(Nodo, false), 0.0);
        let esperado = 71.5 + ms_contexto(64.5);
        assert!((ms_primeros(71.5, Coordinador, false, 128) - esperado).abs() < 1e-9);
    }

    #[test]
    fn arranque_por_rol_reproduce_los_puntos_medidos() {
        // coordinador: ~6,1 s (T1.20) y 5,4 s (T1.23 caso 2, 257 tokens); nodo: ~2,95 s (T1.23 caso 1)
        let (c, n) = (arranque_s(Coordinador, true), arranque_s(Nodo, true));
        assert!((c - 5.42).abs() < 0.1, "{c}");
        assert!((n - 2.95).abs() < 0.1, "{n}");
        assert!(n < c);
        // medios de 128 tokens: el coordinador paga mas que el nodo, mismo regimen
        let mc = ms_primeros(71.5, Coordinador, true, 128);
        let mn = ms_primeros(71.5, Nodo, true, 128);
        assert!(mc > mn && mn > ms_primeros(71.5, Nodo, false, 128));
    }

    #[test]
    fn contexto_es_cero_en_la_posicion_cero() {
        assert_eq!(ms_contexto(0.0), 0.0);
        assert!((ms_contexto(100.0) - 100.0 * K_CONTEXTO_MS).abs() < 1e-12);
        assert!(ms_contexto(512.0) > ms_contexto(256.0));
    }

    #[test]
    fn recalibracion_reproduce_las_medianas_de_la_pc() {
        // (base de T1.12b en ms, mediana medida de `calculo paso` con token >= 200, mediana de t):
        // T1.20 nodo 30-47 (512), T1.23 coordinador 0-17 (512), T1.23 nodo 30-47 (256).
        let series = [
            (52.6465, 64.03, 356.0),
            (40.5454, 48.39, 356.0),
            (52.6465, 60.41, 228.0),
        ];
        for (base, mediana, pos) in series {
            let modelo = base / EFIC_CABE + ms_contexto(pos);
            assert!(
                (modelo - mediana).abs() / mediana < 0.035,
                "{modelo} contra {mediana}"
            );
        }
    }

    #[test]
    fn solo_mmap_informa_arranque() {
        // residente 67,2 GB sobre RAM 60 GB -> r = 1,12: mmap
        let m = modelo(1.0);
        let s = solo(&m, &equipo("a", 24.0, 60.0, "NVMe"), 128).unwrap();
        assert!(s.arranque_s > 0.0);
        assert!(s.tok_s_primeros_n < s.tok_s);
        let c = solo(&m, &equipo("b", 24.0, 100.0, "NVMe"), 128).unwrap();
        assert_eq!(c.arranque_s, 0.0);
    }

    #[test]
    fn nodo_con_mmap_paga_su_arranque() {
        // 48 capas: cada mitad pesa 33,6 GB residentes; RAM 30 GB -> r = 1,12 (mmap) en el nodo, 100 GB en el coordinador
        let m = modelo(1.0);
        let c = equipo("c", 24.0, 100.0, "NVMe");
        let n = equipo("n", 24.0, 30.0, "NVMe");
        let r = repartido(&m, &c, &n, 23, 5.0, 128).unwrap();
        assert_eq!(r.arranque_s, 0.0);
        assert!(r.arranque_nodo_s > 2.0, "{}", r.arranque_nodo_s);
        assert!(r.tok_s_primeros_n < r.tok_s);
    }

    #[test]
    fn repartos_ordena_e_incluye_los_dos_roles() {
        let m = modelo(1.0);
        let a = equipo("a", 30.0, 40.0, "NVMe");
        let b = equipo("b", 15.0, 40.0, "NVMe");
        let r = repartos(&m, &a, &b, 5.0, 128, Some(23)).unwrap();
        // cortes 1, 3, ..., 45 (23 cortes) x 2 roles
        assert_eq!(r.repartos.len(), 46);
        assert!(
            r.repartos
                .iter()
                .any(|f| f.coordina == "a" && f.nodo == "b")
        );
        assert!(
            r.repartos
                .iter()
                .any(|f| f.coordina == "b" && f.nodo == "a")
        );
        assert!(
            r.repartos
                .windows(2)
                .all(|w| w[0].reparto.tok_s >= w[1].reparto.tok_s)
        );
        assert_eq!(r.repartos[0].puesto, 1);
        assert_eq!(r.repartos[0].marcas[0], "mejor-1");
        assert_eq!(r.repartos[1].marcas[0], "mejor-2");
        // la referencia es el corte 23 con `a` coordinando, y solo esa fila
        let refs: Vec<_> = r
            .repartos
            .iter()
            .filter(|f| f.marcas.contains(&"referencia".to_string()))
            .collect();
        assert_eq!(refs.len(), 1);
        assert_eq!(
            (refs[0].coordina.as_str(), refs[0].reparto.corte),
            ("a", 23)
        );
        // el mejor reparto coincide con el mejor corte de `estimar` para el mismo orden de roles
        let est = estimar(&m, &[a.clone(), b.clone()], 5.0, None, 128).unwrap();
        let mejor_ab = r.repartos.iter().find(|f| f.coordina == "a").unwrap();
        assert!(mejor_ab.reparto.tok_s <= est.repartido.unwrap().tok_s + 1e-9);
    }

    #[test]
    fn repartos_corta_cada_dos_capas() {
        let m = modelo(1.0);
        let a = equipo("a", 30.0, 100.0, "NVMe");
        let r = repartos(&m, &a, &a, 0.0, 128, None).unwrap();
        assert!(r.repartos.iter().all(|f| f.reparto.corte % 2 == 1));
        assert!(
            r.repartos
                .iter()
                .any(|f| f.capas_coordinador == "0-17" && f.capas_nodo == "18-47")
        );
    }
}
