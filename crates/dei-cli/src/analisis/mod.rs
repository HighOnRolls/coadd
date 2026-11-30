// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei analizar-ruteo`: reutilizacion, popularidad y coactivacion de los expertos que elige
//! el router, medidas sobre las trazas de `dei trazar` y siempre contra una linea de base.
//! `dei analizar-conjunto` (E2) vive en `conjunto`.

pub mod conjunto;
mod informe;
mod metricas;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::rutas;

/// Semilla de todos los sorteos: misma semilla y mismas trazas dan el mismo JSON.
pub const SEMILLA: u64 = 20_261_121;
/// Repeticiones de las lineas de base barajadas.
pub const REPETICIONES: usize = 20;
/// Capacidades de la cache LRU por capa, en expertos (de menor a mayor).
pub const CAPACIDADES_LRU: [usize; 4] = [8, 16, 24, 32];
/// Los ids de experto son `u8` en las trazas: hasta 256 expertos.
pub const MAX_EXPERTOS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fase {
    Prompt,
    Generado,
}

impl Fase {
    pub const TODAS: [Fase; 2] = [Fase::Prompt, Fase::Generado];

    pub fn indice(self) -> usize {
        match self {
            Fase::Prompt => 0,
            Fase::Generado => 1,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Fase::Prompt => "prompt",
            Fase::Generado => "generado",
        }
    }
}

/// Conjunto de expertos como bitset de 256 bits.
pub type Conjunto = [u64; 4];

/// Un token de una traza: el conjunto de expertos elegido en cada capa.
pub struct Paso {
    pub fase: Fase,
    pub token: i32,
    /// Texto del token; `None` si la traza no lo trae (trazas anteriores a E2).
    pub texto: Option<String>,
    /// [capa]
    pub conjuntos: Vec<Conjunto>,
    /// [capa][k], en el orden del archivo.
    pub expertos: Vec<Vec<u8>>,
    /// [capa][k]
    pub pesos: Vec<Vec<f32>>,
}

/// Un prompt entero: sus tokens de prompt seguidos de los generados.
pub struct PromptTraza {
    pub id: String,
    pub pasos: Vec<Paso>,
}

/// Todas las trazas ya validadas.
pub struct Trazas {
    pub prompts: Vec<PromptTraza>,
    pub capas: usize,
    pub k: usize,
    /// Cantidad de expertos por capa.
    pub e: usize,
}

/// Una linea de `<id>.jsonl`. `texto` solo lo usa `analizar-conjunto`.
#[derive(Deserialize, Debug, Clone)]
pub struct LineaJson {
    pub fase: Fase,
    pub pos: u32,
    pub token: i32,
    #[serde(default)]
    pub texto: Option<String>,
    pub expertos: Vec<Vec<u8>>,
    pub pesos: Vec<Vec<f32>>,
}

/// Generador SplitMix64: pequeno, reproducible entre versiones y sin dependencias.
pub struct Azar(u64);

impl Azar {
    pub fn nuevo(semilla: u64) -> Self {
        Azar(semilla)
    }

    pub fn siguiente(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Entero en `0..n` (n > 0), sin sesgo apreciable para n chico.
    pub fn por_debajo(&mut self, n: usize) -> usize {
        ((u128::from(self.siguiente()) * n as u128) >> 64) as usize
    }

    /// Fisher-Yates.
    pub fn barajar<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.por_debajo(i + 1);
            v.swap(i, j);
        }
    }
}

/// Valida las lineas de cada prompt y arma las trazas. `e_pedido`: cantidad de expertos si se
/// conoce; si no, sale de los datos (mayor id + 1).
pub fn validar(
    crudos: Vec<(String, Vec<LineaJson>)>,
    e_pedido: Option<usize>,
) -> Result<Trazas, String> {
    if crudos.is_empty() {
        return Err("no hay trazas para analizar".into());
    }
    if e_pedido.is_some_and(|e| e == 0 || e > MAX_EXPERTOS) {
        return Err(format!(
            "--expertos tiene que estar entre 1 y {MAX_EXPERTOS}"
        ));
    }
    let (mut capas, mut k, mut mayor_id) = (0usize, 0usize, 0usize);
    let mut prompts = Vec::with_capacity(crudos.len());
    for (id, lineas) in crudos {
        if lineas.is_empty() {
            return Err(format!("{id}: la traza esta vacia"));
        }
        let mut pasos = Vec::with_capacity(lineas.len());
        let mut hubo_generado = false;
        for (n, l) in lineas.into_iter().enumerate() {
            let donde = format!("{id}: linea {}", n + 1);
            if l.pos as usize != n {
                return Err(format!(
                    "{donde}: la posicion es {} y se esperaba {n} (posiciones con hueco o repetidas)",
                    l.pos
                ));
            }
            if l.fase == Fase::Generado {
                hubo_generado = true;
            } else if hubo_generado {
                return Err(format!(
                    "{donde}: un token de prompt despues de uno generado"
                ));
            }
            if capas == 0 {
                capas = l.expertos.len();
                k = l.expertos.first().map_or(0, Vec::len);
                if capas == 0 || k == 0 {
                    return Err(format!("{donde}: sin capas o sin expertos por capa"));
                }
            }
            if l.expertos.len() != capas || l.pesos.len() != capas {
                return Err(format!(
                    "{donde}: tiene {} capas de expertos y {} de pesos; en el resto son {capas}",
                    l.expertos.len(),
                    l.pesos.len()
                ));
            }
            let mut conjuntos = Vec::with_capacity(capas);
            for (c, (ex, pe)) in l.expertos.iter().zip(&l.pesos).enumerate() {
                if ex.len() != k || pe.len() != k {
                    return Err(format!(
                        "{donde}, capa {c}: {} expertos y {} pesos; en el resto k es {k}",
                        ex.len(),
                        pe.len()
                    ));
                }
                if pe.iter().any(|p| !p.is_finite()) {
                    return Err(format!("{donde}, capa {c}: hay un peso no finito"));
                }
                let mut conjunto: Conjunto = [0; 4];
                for &x in ex {
                    let x = usize::from(x);
                    if e_pedido.is_some_and(|e| x >= e) {
                        return Err(format!(
                            "{donde}, capa {c}: el experto {x} esta fuera de 0..{}",
                            e_pedido.unwrap_or(0)
                        ));
                    }
                    mayor_id = mayor_id.max(x);
                    conjunto[x / 64] |= 1 << (x % 64);
                }
                let distintos: u32 = conjunto.iter().map(|w| w.count_ones()).sum();
                if distintos as usize != k {
                    return Err(format!("{donde}, capa {c}: expertos repetidos en {ex:?}"));
                }
                conjuntos.push(conjunto);
            }
            pasos.push(Paso {
                fase: l.fase,
                token: l.token,
                texto: l.texto,
                conjuntos,
                expertos: l.expertos,
                pesos: l.pesos,
            });
        }
        prompts.push(PromptTraza { id, pasos });
    }
    let e = e_pedido.unwrap_or(mayor_id + 1);
    Ok(Trazas {
        prompts,
        capas,
        k,
        e,
    })
}

/// Lee todas las lineas de un `.jsonl` (se saltean las vacias).
fn leer_lineas(ruta: &Path) -> Result<Vec<LineaJson>, String> {
    let texto = fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    texto
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(n, l)| {
            serde_json::from_str(l).map_err(|e| format!("{}: linea {}: {e}", ruta.display(), n + 1))
        })
        .collect()
}

/// Lee y valida todos los `.jsonl` de una carpeta (el id de cada prompt es el nombre del archivo).
pub fn leer_carpeta(carpeta: &Path, e_pedido: Option<usize>) -> Result<Trazas, String> {
    let entradas = fs::read_dir(carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;
    let mut archivos: Vec<PathBuf> = entradas
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    archivos.sort();
    if archivos.is_empty() {
        return Err(format!(
            "no hay archivos .jsonl en {} (primero correr `dei trazar`)",
            carpeta.display()
        ));
    }
    let mut crudos = Vec::with_capacity(archivos.len());
    for ruta in archivos {
        let id = ruta
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        crudos.push((id, leer_lineas(&ruta)?));
    }
    validar(crudos, e_pedido)
}

pub struct Opciones {
    pub trazas: Option<PathBuf>,
    pub docs: Option<PathBuf>,
    pub expertos: Option<usize>,
}

/// Modelo y commit con los que se hicieron las trazas, tomados de `tiempos-capa-<equipo>.json`.
fn procedencia(docs: &Path, equipo: &str) -> (Option<String>, Option<String>) {
    let leido = fs::read_to_string(docs.join(format!("tiempos-capa-{equipo}.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let campo = |nombre: &str| {
        leido
            .as_ref()
            .and_then(|v| v.get(nombre))
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    (campo("sha256"), campo("llama_cpp_commit"))
}

pub fn ejecutar(opciones: &Opciones) -> Result<(), String> {
    let equipo = rutas::equipo();
    let docs = rutas::carpeta_docs(opciones.docs.as_deref())?;
    let carpeta = match &opciones.trazas {
        Some(c) => c.clone(),
        None => rutas::carpeta_trazas(None)?.join(&equipo),
    };
    let trazas = leer_carpeta(&carpeta, opciones.expertos)?;
    println!(
        "{} prompts, {} capas, k = {}, {} expertos (de {})",
        trazas.prompts.len(),
        trazas.capas,
        trazas.k,
        trazas.e,
        if opciones.expertos.is_some() {
            "--expertos"
        } else {
            "los datos"
        }
    );
    let (sha256_modelo, llama_cpp_commit) = procedencia(&docs, &equipo);
    if sha256_modelo.is_none() {
        eprintln!(
            "aviso: no hay tiempos-capa-{equipo}.json en {}: el informe no lleva sha256 ni commit",
            docs.display()
        );
    }
    let informe = metricas::analizar(&trazas, &equipo, sha256_modelo, llama_cpp_commit);
    let json = serde_json::to_string_pretty(&informe).map_err(|e| e.to_string())? + "\n";
    let (ruta_json, ruta_md) = (
        docs.join(format!("ruteo-{equipo}.json")),
        docs.join(format!("ruteo-{equipo}.md")),
    );
    fs::write(&ruta_json, json).map_err(|e| format!("{}: {e}", ruta_json.display()))?;
    fs::write(&ruta_md, informe::markdown(&informe))
        .map_err(|e| format!("{}: {e}", ruta_md.display()))?;
    println!("escrito {} y {}", ruta_json.display(), ruta_md.display());
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod pruebas {
    use super::*;

    /// Una linea con el mismo conjunto en todas las capas y pesos parejos.
    pub fn linea(fase: Fase, pos: u32, capas: usize, expertos: &[u8]) -> LineaJson {
        por_capa(fase, pos, &vec![expertos.to_vec(); capas])
    }

    /// Una linea con un conjunto distinto por capa.
    pub fn por_capa(fase: Fase, pos: u32, conjuntos: &[Vec<u8>]) -> LineaJson {
        LineaJson {
            fase,
            pos,
            token: i32::try_from(pos).unwrap(),
            texto: None,
            expertos: conjuntos.to_vec(),
            pesos: conjuntos
                .iter()
                .map(|c| vec![1.0 / c.len() as f32; c.len()])
                .collect(),
        }
    }

    /// Trazas validadas a partir de `(id, lineas)`.
    pub fn trazas(crudos: Vec<(&str, Vec<LineaJson>)>, e: usize) -> Trazas {
        validar(
            crudos
                .into_iter()
                .map(|(id, l)| (id.to_string(), l))
                .collect(),
            Some(e),
        )
        .unwrap()
    }

    #[test]
    fn el_azar_es_reproducible_y_baraja_sin_perder_elementos() {
        let (mut a, mut b) = (Azar::nuevo(7), Azar::nuevo(7));
        assert!((0..20).all(|_| a.siguiente() == b.siguiente()));
        assert_ne!(Azar::nuevo(7).siguiente(), Azar::nuevo(8).siguiente());
        let mut azar = Azar::nuevo(1);
        assert!((0..1000).all(|_| azar.por_debajo(10) < 10));
        let mut v: Vec<u32> = (0..50).collect();
        azar.barajar(&mut v);
        assert_ne!(v, (0..50).collect::<Vec<_>>());
        v.sort_unstable();
        assert_eq!(v, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn validar_acepta_trazas_bien_formadas_y_saca_e_de_los_datos() {
        let t = validar(
            vec![(
                "p".into(),
                vec![
                    linea(Fase::Prompt, 0, 2, &[0, 1, 9]),
                    linea(Fase::Generado, 1, 2, &[2, 3, 63]),
                ],
            )],
            None,
        )
        .unwrap();
        assert_eq!((t.capas, t.k, t.e), (2, 3, 64));
        assert_eq!(t.prompts[0].pasos.len(), 2);
    }

    #[test]
    fn validar_rechaza_posiciones_con_hueco() {
        let e = validar(
            vec![(
                "p".into(),
                vec![
                    linea(Fase::Prompt, 0, 1, &[0, 1]),
                    linea(Fase::Prompt, 2, 1, &[0, 1]),
                ],
            )],
            None,
        )
        .err()
        .unwrap();
        assert!(e.contains("posicion"), "{e}");
    }

    #[test]
    fn validar_rechaza_formas_inconsistentes_y_datos_invalidos() {
        let error = |lineas: Vec<LineaJson>, e: Option<usize>| {
            validar(vec![("p".into(), lineas)], e).err().unwrap()
        };
        // distinta cantidad de capas
        assert!(
            error(
                vec![
                    linea(Fase::Prompt, 0, 2, &[0, 1]),
                    linea(Fase::Prompt, 1, 3, &[0, 1])
                ],
                None
            )
            .contains("capas")
        );
        // distinto k
        assert!(
            error(
                vec![
                    linea(Fase::Prompt, 0, 1, &[0, 1]),
                    linea(Fase::Prompt, 1, 1, &[0, 1, 2])
                ],
                None
            )
            .contains("k es")
        );
        // id fuera de rango
        assert!(error(vec![linea(Fase::Prompt, 0, 1, &[0, 70])], Some(64)).contains("fuera de"));
        // expertos repetidos en una capa
        assert!(error(vec![linea(Fase::Prompt, 0, 1, &[3, 3])], None).contains("repetidos"));
        // prompt despues de generado
        assert!(
            error(
                vec![
                    linea(Fase::Generado, 0, 1, &[0, 1]),
                    linea(Fase::Prompt, 1, 1, &[0, 1])
                ],
                None
            )
            .contains("despues de uno generado")
        );
        // peso no finito
        let mut mala = linea(Fase::Prompt, 0, 1, &[0, 1]);
        mala.pesos[0][0] = f32::NAN;
        assert!(error(vec![mala], None).contains("no finito"));
        // sin trazas y traza vacia
        assert!(validar(vec![], None).is_err());
        assert!(validar(vec![("p".into(), vec![])], None).is_err());
        // e pedido fuera de limites
        assert!(
            validar(
                vec![("p".into(), vec![linea(Fase::Prompt, 0, 1, &[0])])],
                Some(300)
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "necesita las trazas de T0.5 en trazas/DESKTOP-3HOB43F/"]
    fn analiza_las_trazas_reales_de_forma_reproducible() {
        let carpeta = crate::rutas::raiz_repo()
            .unwrap()
            .join("trazas")
            .join("DESKTOP-3HOB43F");
        if !carpeta.is_dir() {
            eprintln!("INFO: no existe {}: se omite", carpeta.display());
            return;
        }
        let t = leer_carpeta(&carpeta, None).unwrap();
        assert_eq!((t.prompts.len(), t.capas, t.k), (6, 16, 8));
        assert!(t.e <= 64 && t.e > 8, "E = {}", t.e);
        let uno = serde_json::to_string(&super::metricas::analizar(&t, "x", None, None)).unwrap();
        let dos = serde_json::to_string(&super::metricas::analizar(&t, "x", None, None)).unwrap();
        assert_eq!(
            uno, dos,
            "misma semilla y mismas trazas deben dar el mismo JSON"
        );
        assert!(uno.contains("\"fase\":\"prompt\"") && uno.contains("\"fase\":\"generado\""));
    }

    #[test]
    fn una_linea_del_jsonl_de_t0_5_se_lee() {
        let texto = r#"{"fase":"generado","pos":3,"token":187,"texto":"\n","expertos":[[1,2],[3,4]],"pesos":[[0.5,0.25],[0.4,0.3]]}"#;
        let l: LineaJson = serde_json::from_str(texto).unwrap();
        assert_eq!((l.fase, l.pos, l.token), (Fase::Generado, 3, 187));
        assert_eq!(l.expertos, vec![vec![1, 2], vec![3, 4]]);
    }
}
