// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `dei planificar` (T3.3): reparto de capas por reglas simples, sin constantes nuevas del
//! estimador (ADR-0022 punto 6). Las reglas estan en `docs/specs/T3.3-reparto-por-reglas.md`.

use std::path::Path;

use serde::Deserialize;

use crate::simulador::gguf;

/// Reserva del sistema por equipo cuando no hay otra fuente (el estimador no usa ninguna).
pub const RESERVA_BYTES: u64 = 3_000_000_000;

#[derive(Debug, Clone, Deserialize)]
struct DiscoMin {
    clase: String,
}

/// Lo que se usa del JSON de `dei equipo medir` (el resto se ignora).
#[derive(Debug, Clone, Deserialize)]
pub struct EquipoJson {
    pub equipo: String,
    #[serde(default)]
    pub nucleos_fisicos: Option<usize>,
    #[serde(default)]
    pub ram_total_bytes: Option<u64>,
    #[serde(default)]
    pub ram_libre_bytes: Option<u64>,
    pub memoria_gb_s_n_hilos: f64,
    #[serde(default)]
    disco: Option<DiscoMin>,
}

/// Un equipo ya reducido a lo que usan las reglas.
#[derive(Debug, Clone)]
pub struct Equipo {
    pub nombre: String,
    /// Regla 1: min(RAM total - reserva, tope del dueno).
    pub usable: u64,
    /// Disco mecanico (sin disco medido se asume rapido, como el estimador).
    pub lento: bool,
    /// K3b: el dueno puso un tope de RAM al proceso (T3.5): lo que pase el tope no puede leer del
    /// disco por mmap (el contexto no se crea), asi que se recorta como un disco lento.
    pub tope_duro: bool,
    pub velocidad: f64,
}

impl Equipo {
    /// `con_nucleos`: velocidad = GB/s de memoria x nucleos fisicos (ajuste de T3.3 por Q6);
    /// sin eso, solo GB/s (la regla 3 literal).
    pub fn desde_json(
        j: &EquipoJson,
        tope: Option<u64>,
        con_nucleos: bool,
    ) -> Result<Equipo, String> {
        // Sin RAM total (MELINA no la midio) se usa la libre, que es mas chica: del lado seguro.
        let base = match (j.ram_total_bytes, j.ram_libre_bytes) {
            (Some(t), _) => t.saturating_sub(RESERVA_BYTES),
            (None, Some(l)) => l,
            (None, None) => return Err(format!("{}: el JSON no trae RAM", j.equipo)),
        };
        if !j.memoria_gb_s_n_hilos.is_finite() || j.memoria_gb_s_n_hilos <= 0.0 {
            return Err(format!("{}: memoria_gb_s_n_hilos invalido", j.equipo));
        }
        let nuc = if con_nucleos {
            j.nucleos_fisicos.unwrap_or(1).max(1) as f64
        } else {
            1.0
        };
        Ok(Equipo {
            nombre: j.equipo.clone(),
            usable: tope.map_or(base, |t| base.min(t)),
            lento: j.disco.as_ref().is_some_and(|d| d.clase == "HDD"),
            tope_duro: tope.is_some(),
            velocidad: j.memoria_gb_s_n_hilos * nuc,
        })
    }
}

/// Bytes de KV (f16) por token de todas las capas, de los metadatos del GGUF (clave `<arch>.…`).
/// 0 si faltan: el margen queda en el piso fijo.
fn kv_por_token(meta: &std::collections::HashMap<String, u64>) -> f64 {
    let busca = |sufijo: &str| {
        meta.iter()
            .find(|(k, _)| k.ends_with(sufijo))
            .map(|(_, v)| *v as f64)
    };
    let (Some(capas), Some(kv), Some(emb), Some(cab)) = (
        busca(".block_count"),
        busca(".attention.head_count_kv"),
        busca(".embedding_length"),
        busca(".attention.head_count"),
    ) else {
        return 0.0;
    };
    let dim = busca(".attention.key_length").unwrap_or(emb / cab);
    let dim_v = busca(".attention.value_length").unwrap_or(dim);
    capas * kv * (dim + dim_v) * 2.0
}

/// Bytes por capa y lo que no es capa (salida y normas finales; van en el ultimo bloque).
/// El embedding no cuenta: por token se lee una fila.
#[derive(Debug, Clone, Default)]
pub struct ModeloBytes {
    pub capas: Vec<f64>,
    pub extra: f64,
    /// Bytes de KV por token sumando todas las capas (K y V en f16).
    pub kv_token: f64,
    /// K3b: lo que cada equipo reserva fuera de los pesos (KV + buffers de computo); `repartir` lo
    /// resta de la RAM utilizable. 0 = sin margen (planificador sin contexto).
    pub margen: f64,
}

/// K3b: buffers de computo de llama.cpp + runtime + deriva del contexto, por equipo. Conservador:
/// los buffers reales de Qwen3-30B con lote 512 miden unos 0,3-0,5 GB; se reserva 1 GiB.
pub const MARGEN_FIJO_BYTES: f64 = 1_073_741_824.0;

impl ModeloBytes {
    pub fn desde_gguf(ruta: &Path) -> Result<ModeloBytes, String> {
        let (tensores, meta) = gguf::leer_cabecera(ruta)?;
        let c = gguf::costos_de_tensores(&tensores)?;
        Ok(ModeloBytes {
            capas: c
                .capas
                .iter()
                .map(|l| {
                    l.atencion.bytes
                        + l.router.bytes
                        + l.fijo.bytes
                        + l.expertos.bytes
                        + l.otros.bytes
                })
                .collect(),
            extra: c.salida.bytes + c.otros.bytes,
            kv_token: kv_por_token(&meta),
            margen: 0.0,
        })
    }
    /// K3b: con el `n_ctx` configurado, margen por equipo = KV de todas las capas + `MARGEN_FIJO_BYTES`.
    /// shortcut: cada equipo reserva el KV de TODAS las capas (de mas para el que tiene un bloque
    /// parcial); afinar por cantidad de capas del bloque si sobra RAM de mas.
    pub fn con_contexto(mut self, n_ctx: u32) -> Self {
        self.margen = MARGEN_FIJO_BYTES + self.kv_token * f64::from(n_ctx);
        self
    }
    pub fn pesos(&self) -> f64 {
        self.capas.iter().sum::<f64>() + self.extra
    }
    fn bytes(&self, desde: usize, hasta: usize) -> f64 {
        let e = if hasta + 1 == self.capas.len() {
            self.extra
        } else {
            0.0
        };
        self.capas[desde..=hasta].iter().sum::<f64>() + e
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bloque {
    /// Indice en la lista de equipos que se paso.
    pub equipo: usize,
    pub desde: usize,
    pub hasta: usize,
    pub bytes: f64,
    /// Entra en la RAM utilizable; si no, el bloque lee del disco (mmap).
    pub entra: bool,
}

#[derive(Debug)]
pub struct Reparto {
    pub bloques: Vec<Bloque>,
    pub reglas: Vec<String>,
}

/// Reglas 2, 3 y 4. El primer equipo es el coordinador.
pub fn repartir(m: &ModeloBytes, eq: &[Equipo]) -> Result<Reparto, String> {
    let n = m.capas.len();
    if n == 0 || eq.is_empty() {
        return Err("hace falta un modelo con capas y al menos un equipo".into());
    }
    let mut reglas = Vec::new();
    // K3b: cada equipo guarda `margen` para KV y buffers; las capas entran en `usable - margen`.
    let eq: Vec<Equipo> = eq
        .iter()
        .map(|e| Equipo {
            usable: e.usable.saturating_sub(m.margen as u64),
            ..e.clone()
        })
        .collect();
    let eq = eq.as_slice();
    let pesos = m.pesos();
    let gb = |b: f64| b / 1e9;

    // Regla 2: coordinador + los de mas RAM utilizable, hasta alcanzar los pesos.
    let mut orden: Vec<usize> = (1..eq.len()).collect();
    orden.sort_by_key(|&i| std::cmp::Reverse(eq[i].usable));
    let mut sel = vec![0usize];
    let mut suma = eq[0].usable as f64;
    for i in orden {
        if suma >= pesos {
            break;
        }
        sel.push(i);
        suma += eq[i].usable as f64;
    }
    sel.sort_unstable();
    sel.truncate(n); // un equipo sin capa no es nodo
    if suma >= pesos {
        reglas.push(format!(
            "regla 2: {} de {} equipos; RAM utilizable sumada {:.1} GB >= pesos {:.1} GB",
            sel.len(),
            eq.len(),
            gb(suma),
            gb(pesos)
        ));
    } else {
        reglas.push(format!(
            "regla 2: todos los equipos ({}); el modelo ({:.1} GB) no entra ni en la RAM sumada ({:.1} GB)",
            sel.len(),
            gb(pesos),
            gb(suma)
        ));
    }

    // Regla 3: discos lentos tienen tope de capas; el resto se reparte por velocidad.
    let k = sel.len();
    let mayor = m.capas.iter().copied().fold(0.0, f64::max);
    let tope_capas = |j: usize| -> usize {
        let extra = if j + 1 == k { m.extra } else { 0.0 };
        let r = (eq[sel[j]].usable as f64 - extra).max(0.0);
        ((r / mayor) as usize).max(1)
    };
    let mut cuentas = vec![0usize; k];
    let mut libres: Vec<usize> = (0..k).collect();
    let mut restan = n;
    loop {
        let sv: f64 = libres.iter().map(|&j| eq[sel[j]].velocidad).sum();
        let recortar = libres.iter().copied().find(|&j| {
            (eq[sel[j]].lento || eq[sel[j]].tope_duro)
                && restan as f64 * eq[sel[j]].velocidad / sv > tope_capas(j) as f64
        });
        let Some(j) = recortar else { break };
        let c = tope_capas(j).min(restan);
        cuentas[j] = c;
        restan -= c;
        libres.retain(|&x| x != j);
        reglas.push(format!(
            "regla 3: {} (disco lento o tope de RAM) recortado a {c} capas, las que entran en {:.1} GB",
            eq[sel[j]].nombre,
            gb(eq[sel[j]].usable as f64)
        ));
        if libres.is_empty() {
            break;
        }
    }
    let (reparto_entre, motivo) = if libres.is_empty() {
        if restan > 0 {
            reglas.push(
                "regla 3: todos los equipos tienen disco lento y no alcanza la RAM: se rompe el tope de capas"
                    .into(),
            );
        }
        ((0..k).collect::<Vec<_>>(), true)
    } else {
        (libres, false)
    };
    if restan > 0 {
        let sv: f64 = reparto_entre.iter().map(|&j| eq[sel[j]].velocidad).sum();
        let ideal: Vec<f64> = reparto_entre
            .iter()
            .map(|&j| restan as f64 * eq[sel[j]].velocidad / sv)
            .collect();
        let mut dados: Vec<usize> = ideal.iter().map(|x| *x as usize).collect();
        let mut falta = restan - dados.iter().sum::<usize>();
        let mut por_resto: Vec<usize> = (0..ideal.len()).collect();
        por_resto.sort_by(|&a, &b| {
            (ideal[b] - dados[b] as f64).total_cmp(&(ideal[a] - dados[a] as f64))
        });
        for &i in por_resto.iter().cycle().take(falta) {
            dados[i] += 1;
            falta -= 1;
        }
        debug_assert_eq!(falta, 0);
        for (&j, d) in reparto_entre.iter().zip(dados) {
            cuentas[j] += d;
        }
        if !motivo {
            reglas.push(format!(
                "regla 3: {restan} capas restantes en proporcion a la velocidad entre {}",
                reparto_entre
                    .iter()
                    .map(|&j| eq[sel[j]].nombre.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    // Todo nodo lleva al menos una capa (el coordinador, el bloque 0).
    for j in 0..k {
        if cuentas[j] == 0 {
            let mayor_j = (0..k).max_by_key(|&x| cuentas[x]).unwrap_or(0);
            cuentas[mayor_j] -= 1;
            cuentas[j] = 1;
        }
    }

    // Regla 4: bloques contiguos en el orden de --equipo.
    let mut bloques = Vec::new();
    let mut ini = 0;
    for (j, c) in cuentas.iter().enumerate() {
        let hasta = ini + c - 1;
        let bytes = m.bytes(ini, hasta);
        bloques.push(Bloque {
            equipo: sel[j],
            desde: ini,
            hasta,
            bytes,
            entra: bytes <= eq[sel[j]].usable as f64,
        });
        ini = hasta + 1;
    }
    Ok(Reparto { bloques, reglas })
}

/// Esqueleto de plan.rs: faltan PeerIds, rutas y sha256 (los completa el armado de bloques).
pub fn esqueleto_plan(modelo: &Path, eq: &[Equipo], r: &Reparto) -> String {
    let mut t = format!(
        "# Esqueleto de `dei planificar` (T3.3): completar PeerId, ruta y sha256 de cada bloque.\nmodelo = {:?}\n",
        modelo.display().to_string()
    );
    for (i, b) in r.bloques.iter().enumerate() {
        let archivo = format!("bloque-{}-{}.gguf", b.desde, b.hasta);
        if i == 0 {
            t += &format!(
                "[primer_bloque] # {}\nruta = {archivo:?}\nhasta = {}\n",
                eq[b.equipo].nombre, b.hasta
            );
        } else {
            t += &format!(
                "[[nodos]] # {}\nmultiaddr = \"/ip4/<IP>/tcp/<PUERTO>/p2p/<PeerId>\"\nruta = {archivo:?}\ndesde = {}\nhasta = {}\nsha256 = \"<64 hex>\"\n",
                eq[b.equipo].nombre, b.desde, b.hasta
            );
        }
    }
    t
}

pub fn ejecutar(
    modelo: &Path,
    equipos: &[std::path::PathBuf],
    topes_gb: &[f64],
    salida: Option<&Path>,
) -> Result<(), String> {
    if !topes_gb.is_empty() && topes_gb.len() != equipos.len() {
        return Err(format!(
            "--tope-ram-gb va una vez por equipo ({} equipos, {} topes)",
            equipos.len(),
            topes_gb.len()
        ));
    }
    let mut eq = Vec::new();
    for (i, ruta) in equipos.iter().enumerate() {
        let txt = std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
        let j: EquipoJson =
            serde_json::from_str(&txt).map_err(|e| format!("{}: {e}", ruta.display()))?;
        let tope = topes_gb.get(i).map(|g| (g * 1e9) as u64);
        eq.push(Equipo::desde_json(&j, tope, true)?);
    }
    let m = ModeloBytes::desde_gguf(modelo)?;
    let r = repartir(&m, &eq)?;
    println!(
        "modelo: {} capas, pesos {:.2} GB",
        m.capas.len(),
        m.pesos() / 1e9
    );
    for b in &r.bloques {
        let e = &eq[b.equipo];
        println!(
            "{}: capas {}-{} ({}) · {:.2} GB · RAM utilizable {:.2} GB · {}",
            e.nombre,
            b.desde,
            b.hasta,
            b.hasta - b.desde + 1,
            b.bytes / 1e9,
            e.usable as f64 / 1e9,
            if b.entra {
                "entra en RAM"
            } else {
                "lee del disco"
            }
        );
    }
    for l in &r.reglas {
        println!("{l}");
    }
    if let Some(s) = salida {
        std::fs::write(s, esqueleto_plan(modelo, &eq, &r))
            .map_err(|e| format!("{}: {e}", s.display()))?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// Nulo del criterio: capas en partes iguales entre todos los equipos.
    fn partes_iguales(capas: usize, equipos: usize) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        let mut ini = 0;
        for i in 0..equipos {
            let n = capas / equipos + usize::from(i < capas % equipos);
            if n > 0 {
                v.push((ini, ini + n - 1));
            }
            ini += n;
        }
        v
    }

    fn json(f: &str) -> EquipoJson {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reportes");
        serde_json::from_str(&std::fs::read_to_string(raiz.join(f)).unwrap()).unwrap()
    }

    /// Orden de T2.10: PC (coordinador), servidor (medido, T3.3b), MELINA.
    fn equipos(con_nucleos: bool, con_servidor: bool) -> Vec<Equipo> {
        let eq = |f: &str| Equipo::desde_json(&json(f), None, con_nucleos).unwrap();
        let mut v = vec![eq("T1.26-crudos/equipo-principal.json")];
        if con_servidor {
            v.push(eq("T3.3-crudos/equipo-servidor.json"));
        }
        v.push(eq("T1.26-crudos/equipo-melina.json"));
        v
    }

    /// Bytes de los GGUF reales (cabecera; todas las capas pesan lo mismo en estos dos modelos).
    fn q6() -> ModeloBytes {
        ModeloBytes {
            capas: vec![Q6_CAPA; 48],
            extra: Q6_EXTRA,
            ..Default::default()
        }
    }
    fn gptoss() -> ModeloBytes {
        ModeloBytes {
            capas: vec![GPTOSS_CAPA; 36],
            extra: GPTOSS_EXTRA,
            ..Default::default()
        }
    }
    const Q6_CAPA: f64 = 512_001_024.0;
    const Q6_EXTRA: f64 = 255_260_672.0;
    const GPTOSS_CAPA: f64 = 1_726_212_608.0;
    const GPTOSS_EXTRA: f64 = 615_340_800.0;

    fn rangos(r: &Reparto) -> Vec<(usize, usize, usize)> {
        r.bloques
            .iter()
            .map(|b| (b.equipo, b.desde, b.hasta))
            .collect()
    }

    fn sin_pasar_tope(r: &Reparto, eq: &[Equipo]) {
        for b in &r.bloques {
            let e = &eq[b.equipo];
            // Un bloque mas grande que la RAM utilizable lee del disco (mmap): no suma residente.
            if e.lento {
                assert!(b.bytes <= e.usable as f64, "{} pasa su tope", e.nombre);
            }
            assert_eq!(b.entra, b.bytes <= e.usable as f64);
        }
    }

    fn qwen3_30b_meta() -> std::collections::HashMap<String, u64> {
        [
            ("qwen3moe.block_count", 48),
            ("qwen3moe.attention.head_count_kv", 4),
            ("qwen3moe.attention.head_count", 32),
            ("qwen3moe.attention.key_length", 128),
            ("qwen3moe.embedding_length", 2048),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect()
    }

    /// K3b: nodo de tope 9,6 GB y Qwen3-30B Q4_K_M (48 capas ~0,39 GB, dimensiones del GGUF):
    /// con el margen de contexto (n_ctx 4096) las capas del nodo entran en `tope - margen`.
    /// Nulo: sin margen (como antes) el nodo recibe capas de mas y pasa `tope - margen`.
    #[test]
    fn el_margen_de_contexto_saca_capas_del_nodo_chico() {
        const CAPA: f64 = 390_000_000.0;
        let kv = kv_por_token(&qwen3_30b_meta());
        assert!((kv - 48.0 * 4.0 * 256.0 * 2.0).abs() < 1e-6, "{kv}");
        let base = ModeloBytes {
            capas: vec![CAPA; 48],
            extra: 600_000_000.0,
            kv_token: kv,
            margen: 0.0,
        };
        let con = base.clone().con_contexto(4096);
        let esperado = MARGEN_FIJO_BYTES + kv * 4096.0;
        assert!((con.margen - esperado).abs() < 1e-6);
        let tope = 9_600_000_000u64;
        let eq = vec![
            Equipo {
                nombre: "pc".into(),
                usable: 14_000_000_000,
                lento: false,
                tope_duro: false,
                velocidad: 100.0,
            },
            Equipo {
                nombre: "nodo".into(),
                usable: tope,
                lento: false,
                tope_duro: true,
                velocidad: 100.0,
            },
        ];
        let capas_del_nodo = |m: &ModeloBytes| {
            let r = repartir(m, &eq).unwrap();
            let b = r.bloques.iter().find(|b| b.equipo == 1).unwrap().clone();
            (b.hasta - b.desde + 1, b.bytes)
        };
        let (n_sin, bytes_sin) = capas_del_nodo(&base);
        let (n_con, bytes_con) = capas_del_nodo(&con);
        assert!(bytes_con + con.margen <= tope as f64, "{bytes_con}");
        assert!(
            bytes_sin + con.margen > tope as f64,
            "el nulo ya entraba: {bytes_sin}"
        );
        assert!(
            n_con < n_sin,
            "con margen {n_con} capas, sin margen {n_sin}"
        );
    }

    #[test]
    fn q6_pc_y_melina() {
        let eq = equipos(true, false);
        let r = repartir(&q6(), &eq).unwrap();
        assert_eq!(rangos(&r), vec![(0, 0, 18), (1, 19, 47)]);
        sin_pasar_tope(&r, &eq);
    }

    #[test]
    fn gptoss_pc_y_melina_pc_0_a_7_medido_0_a_6() {
        for nuc in [false, true] {
            let eq = equipos(nuc, false);
            let r = repartir(&gptoss(), &eq).unwrap();
            assert_eq!(rangos(&r), vec![(0, 0, 7), (1, 8, 35)]);
            sin_pasar_tope(&r, &eq);
        }
    }

    #[test]
    fn q6_con_tres_equipos_elige_dos() {
        let eq = equipos(true, true);
        let r = repartir(&q6(), &eq).unwrap();
        assert_eq!(r.bloques.len(), 2);
        sin_pasar_tope(&r, &eq);
    }

    /// Con el servidor medido (T3.3b) el reparto NO coincide con el medido (0-6 | 7-20 | 21-35):
    /// se fija lo que dan las reglas para que un cambio de regla no pase desapercibido.
    #[test]
    fn gptoss_con_tres_equipos_usa_los_tres_y_no_coincide_con_el_medido() {
        let eq = equipos(true, true);
        let r = repartir(&gptoss(), &eq).unwrap();
        assert_eq!(rangos(&r), vec![(0, 0, 3), (1, 4, 29), (2, 30, 35)]);
        sin_pasar_tope(&r, &eq);
    }

    #[test]
    fn el_tope_del_dueno_se_respeta() {
        let mut eq = equipos(true, false);
        eq[0].usable = eq[0].usable.min(5_000_000_000);
        let r = repartir(&gptoss(), &eq).unwrap();
        assert!(r.bloques[0].bytes <= 5e9, "{:?}", r.bloques[0]);
        assert_eq!(r.bloques[0].desde, 0);
    }

    #[test]
    fn un_equipo_se_lleva_todo_y_el_nulo_reparte_parejo() {
        let eq = equipos(true, false);
        let r = repartir(&q6(), &eq[..1]).unwrap();
        assert_eq!(rangos(&r), vec![(0, 0, 47)]);
        assert_eq!(partes_iguales(48, 3), vec![(0, 15), (16, 31), (32, 47)]);
        assert_eq!(partes_iguales(36, 2), vec![(0, 17), (18, 35)]);
    }

    #[test]
    fn esqueleto_es_toml_valido() {
        let eq = equipos(true, false);
        let r = repartir(&gptoss(), &eq).unwrap();
        let t = esqueleto_plan(Path::new("m.gguf"), &eq, &r);
        let v: toml::Value = toml::from_str(&t).unwrap();
        assert_eq!(v["primer_bloque"]["hasta"].as_integer(), Some(7));
        assert_eq!(v["nodos"][0]["desde"].as_integer(), Some(8));
    }

    /// Tabla del reporte T3.3 (`cargo test tabla_de_validacion -- --nocapture`).
    #[test]
    fn tabla_de_validacion() {
        type Rango = Vec<(usize, usize)>;
        let casos: [(&str, ModeloBytes, bool, Rango); 4] = [
            ("Q6 PC+MELINA", q6(), false, vec![(0, 17), (18, 47)]),
            ("gpt-oss PC+MELINA", gptoss(), false, vec![(0, 6), (7, 35)]),
            ("Q6 PC+srv+MELINA", q6(), true, vec![(0, 17), (18, 47)]),
            (
                "gpt-oss 3 nodos",
                gptoss(),
                true,
                vec![(0, 6), (7, 20), (21, 35)],
            ),
        ];
        let casa = |a: &[(usize, usize)], b: &[(usize, usize)]| {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|(x, y)| x.0.abs_diff(y.0) <= 1 && x.1.abs_diff(y.1) <= 1)
        };
        println!(
            "| caso | variante | reparto por reglas | medido | coincide | nulo (iguales) | nulo coincide |"
        );
        println!("|---|---|---|---|---|---|---|");
        for (nombre, m, srv, medido) in &casos {
            for (var, nuc) in [("literal", false), ("con nucleos", true)] {
                let eq = equipos(nuc, *srv);
                let r = repartir(m, &eq).unwrap();
                let got: Vec<_> = r.bloques.iter().map(|b| (b.desde, b.hasta)).collect();
                let nulo = partes_iguales(m.capas.len(), eq.len());
                // Caso "2 nodos le ganan a 3": el criterio es la cantidad de nodos, no las capas.
                let (c, cn) = if *nombre == "Q6 PC+srv+MELINA" {
                    (got.len() == 2, nulo.len() == 2)
                } else {
                    (casa(&got, medido), casa(&nulo, medido))
                };
                println!("| {nombre} | {var} | {got:?} | {medido:?} | {c} | {nulo:?} | {cn} |");
            }
        }
    }
}
