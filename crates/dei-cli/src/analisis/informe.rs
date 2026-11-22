// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Resumen en Markdown de `ruteo-<equipo>.json`. Solo hechos medidos, sin interpretacion.

use std::fmt::Write as _;

use super::metricas::{Comparacion, Informe, MetricasFase};

/// Escribe en el Markdown la tabla de una metrica para una fase.
type Seccion = fn(&mut String, &MetricasFase);

fn num(x: Option<f64>, decimales: usize) -> String {
    x.map_or_else(|| "—".to_string(), |v| format!("{v:.decimales$}"))
}

fn dif(c: &Comparacion, decimales: usize) -> String {
    match (c.valor, c.base) {
        (Some(v), Some(b)) => format!("{:+.decimales$}", v - b),
        _ => "—".to_string(),
    }
}

fn pct(x: f64) -> String {
    format!("{:.1} %", x * 100.0)
}

fn pct_opcional(x: Option<f64>) -> String {
    x.map_or_else(|| "—".to_string(), pct)
}

fn abreviar(texto: &Option<String>) -> String {
    texto.as_deref().map_or_else(
        || "sin dato".to_string(),
        |t| t[..t.len().min(12)].to_string(),
    )
}

fn solapamiento(m: &mut String, f: &MetricasFase) {
    let s = &f.solapamiento;
    let _ = writeln!(
        m,
        "Solapamiento medio |S(t) ∩ S(t−1)| (de 0 a k). Azar uniforme k²/E = {:.2}. Base: {}.\n\n| capa | observado | barajado | observado − barajado |\n|---|---|---|---|",
        s.azar_uniforme, s.base
    );
    let _ = writeln!(
        m,
        "| **total** | {} | {} | {} |",
        num(s.total.valor, 3),
        num(s.total.base, 3),
        dif(&s.total, 3)
    );
    for (c, x) in s.capas.iter().enumerate() {
        let _ = writeln!(
            m,
            "| {c} | {} | {} | {} |",
            num(x.valor, 3),
            num(x.base, 3),
            dif(x, 3)
        );
    }
    let _ = writeln!(m);
}

fn lru(m: &mut String, f: &MetricasFase) {
    let _ = writeln!(
        m,
        "Acierto medio de la caché LRU por capa (|S(t) ∩ caché| / k), observado / con los tokens barajados dentro del prompt. Caché vacía al empezar cada prompt.\n"
    );
    let mut encabezado = String::from("| capa |");
    let mut separador = String::from("|---|");
    for l in &f.lru {
        let _ = write!(encabezado, " C={} |", l.capacidad);
        separador.push_str("---|");
    }
    let _ = writeln!(m, "{encabezado}\n{separador}");
    let celda = |c: &Comparacion| format!("{} / {}", num(c.valor, 3), num(c.base, 3));
    let mut fila = String::from("| **total** |");
    for l in &f.lru {
        let _ = write!(fila, " {} |", celda(&l.total));
    }
    let _ = writeln!(m, "{fila}");
    for c in 0..f.lru.first().map_or(0, |l| l.capas.len()) {
        let mut fila = format!("| {c} |");
        for l in &f.lru {
            let _ = write!(fila, " {} |", celda(&l.capas[c]));
        }
        let _ = writeln!(m, "{fila}");
    }
    let _ = writeln!(m);
}

fn popularidad(m: &mut String, f: &MetricasFase) {
    let p = &f.popularidad;
    let rango = |g: fn(&super::metricas::PopularidadCapa) -> f64, d: usize| {
        let v = p.capas.iter().map(g);
        let (min, max) = v.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        format!("{:.d$} – {:.d$}", min, max)
    };
    let _ = writeln!(
        m,
        "| métrica | media entre capas | rango entre capas |\n|---|---|---|\n| selecciones de los 8 más usados | {} | {} |\n| selecciones de los 16 más usados | {} | {} |\n| entropía normalizada (1 = uniforme) | {:.3} | {} |\n| máximo / medio | {:.2} | {} |\n| expertos nunca usados | {:.1} | {} |\n",
        pct(p.total.top8),
        rango(|c| c.top8 * 100.0, 1) + " %",
        pct(p.total.top16),
        rango(|c| c.top16 * 100.0, 1) + " %",
        p.total.entropia_normalizada,
        rango(|c| c.entropia_normalizada, 3),
        p.total.max_sobre_medio,
        rango(|c| c.max_sobre_medio, 2),
        p.total.nunca_usados,
        rango(|c| c.nunca_usados, 0),
    );
}

fn coactivacion(m: &mut String, f: &MetricasFase) {
    let c = &f.coactivacion;
    let _ = writeln!(
        m,
        "Media entre capas. Los lift se calculan sobre los pares que aparecieron juntos al menos una vez.\n\n| métrica | valor |\n|---|---|\n| pares con lift > 2 | {} |\n| pares con lift < 0,5 | {} |\n| pares posibles que nunca aparecieron juntos | {} |\n",
        pct_opcional(c.total.frac_lift_mayor_2),
        pct_opcional(c.total.frac_lift_menor_0_5),
        pct(c.total.frac_pares_nunca_juntos)
    );
    let mut todos: Vec<(usize, &super::metricas::ParLift)> = c
        .capas
        .iter()
        .enumerate()
        .flat_map(|(capa, x)| x.mejores.iter().map(move |p| (capa, p)))
        .collect();
    todos.sort_by(|a, b| {
        b.1.lift
            .total_cmp(&a.1.lift)
            .then(b.1.conteo.cmp(&a.1.conteo))
            .then((a.0, a.1.i, a.1.j).cmp(&(b.0, b.1.i, b.1.j)))
    });
    let _ = writeln!(
        m,
        "10 pares de mayor lift entre todas las capas (con al menos 10 coapariciones; el JSON trae los 10 de cada capa):\n\n| capa | par | coapariciones | lift |\n|---|---|---|---|"
    );
    for (capa, p) in todos.iter().take(10) {
        let _ = writeln!(
            m,
            "| {capa} | ({}, {}) | {} | {:.2} |",
            p.i, p.j, p.conteo, p.lift
        );
    }
    let _ = writeln!(m);
}

fn prediccion(m: &mut String, f: &MetricasFase) {
    let p = &f.prediccion;
    let _ = writeln!(
        m,
        "Acierto = |predichos ∩ S(L+1)| / k, dejando un prompt afuera. Base: {}.\n\n| capa L → L+1 | predictor | más populares | predictor − base |\n|---|---|---|---|",
        p.base
    );
    let _ = writeln!(
        m,
        "| **total** | {} | {} | {} |",
        num(p.total.valor, 3),
        num(p.total.base, 3),
        dif(&p.total, 3)
    );
    for (l, x) in p.capas.iter().enumerate() {
        let _ = writeln!(
            m,
            "| {l} → {} | {} | {} | {} |",
            l + 1,
            num(x.valor, 3),
            num(x.base, 3),
            dif(x, 3)
        );
    }
    let _ = writeln!(m);
}

fn pesos(m: &mut String, f: &MetricasFase) {
    let _ = writeln!(
        m,
        "Suma de los k pesos tal como vienen (OLMoE no renormaliza el top-k) y parte del total, renormalizado solo para el análisis, de los primeros 1, 2 y 4 expertos.\n\n| capa | suma de los k pesos | primer experto | primeros 2 | primeros 4 |\n|---|---|---|---|---|"
    );
    let fila = |m: &mut String, nombre: String, p: &super::metricas::PesosCapa| {
        let _ = writeln!(
            m,
            "| {nombre} | {:.3} | {} | {} | {} |",
            p.suma_media,
            pct(p.top1),
            pct(p.top2),
            pct(p.top4)
        );
    };
    fila(m, "**total**".into(), &f.pesos.total);
    for (c, p) in f.pesos.capas.iter().enumerate() {
        fila(m, c.to_string(), p);
    }
    let _ = writeln!(m);
    if let Some(c) = &f.pesos.cola {
        let _ = writeln!(
            m,
            "Fragilidad: parte del total (renormalizado) del 7.º y 8.º experto, sobre todos los pares token-capa.\n\n| expertos | media | p50 | p95 | máximo | < 2 % | < 5 % | < 10 % |\n|---|---|---|---|---|---|---|---|"
        );
        for (n, d) in [
            ("7.º", &c.septimo),
            ("8.º", &c.octavo),
            ("7.º + 8.º", &c.septimo_y_octavo),
        ] {
            let _ = writeln!(
                m,
                "| {n} | {} | {} | {} | {} | {} | {} | {} |",
                pct(d.media),
                pct(d.p50),
                pct(d.p95),
                pct(d.maximo),
                pct(d.bajo_2pct),
                pct(d.bajo_5pct),
                pct(d.bajo_10pct)
            );
        }
        let _ = writeln!(m);
    }
}

pub fn markdown(i: &Informe) -> String {
    let mut m = String::new();
    let _ = writeln!(m, "# Análisis de ruteo — {}\n", i.equipo);
    let _ = writeln!(
        m,
        "- Modelo sha256 `{}` · llama.cpp `{}`.",
        abreviar(&i.sha256_modelo),
        abreviar(&i.llama_cpp_commit)
    );
    let _ = writeln!(
        m,
        "- {} capas, k = {}, {} expertos por capa (E salió de los datos o de `--expertos`). Semilla {}, {} repeticiones en las bases barajadas.",
        i.capas, i.k, i.expertos, i.semilla, i.repeticiones
    );
    let _ = writeln!(
        m,
        "- Tokens: {}.",
        i.fases
            .iter()
            .map(|f| format!("{} {}", f.fase.nombre(), f.tokens))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        m,
        "- Prompts: {}.",
        i.prompts
            .iter()
            .map(|p| format!("{} ({}+{})", p.id, p.tokens_prompt, p.tokens_generados))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        m,
        "- Las secuencias no cruzan de un prompt a otro ni de una fase a otra. Los números de cada sección están separados por fase: `prompt` es texto natural y `generado` es la salida greedy del modelo.\n"
    );

    let secciones: [(&str, Seccion); 6] = [
        ("1. Solapamiento entre tokens seguidos", solapamiento),
        ("2. Caché LRU por capa", lru),
        ("3. Popularidad", popularidad),
        ("4. Coactivación", coactivacion),
        ("5. Predicción de la capa siguiente", prediccion),
        ("6. Concentración de pesos", pesos),
    ];
    for (titulo, escribir) in secciones {
        let _ = writeln!(m, "## {titulo}\n");
        for f in &i.fases {
            let _ = writeln!(m, "### Fase {}\n", f.fase.nombre());
            escribir(&mut m, f);
        }
    }

    let _ = writeln!(
        m,
        "## 7. Bucles en la generación\n\nFracción de los tokens generados que forman parte de un {}-grama de tokens repetido dentro de la misma salida.\n\n| prompt | tokens generados | en bucle |\n|---|---|---|",
        i.bucles.largo_ngrama
    );
    for b in &i.bucles.por_prompt {
        let _ = writeln!(
            m,
            "| {} | {} | {} |",
            b.id,
            b.tokens_generados,
            pct(b.fraccion)
        );
    }
    let _ = writeln!(m, "| **total** | | {} |\n", pct_opcional(i.bucles.total));

    let _ = writeln!(
        m,
        "## 8. Por prompt\n\nSolapamiento observado y barajado (media entre capas) y acierto LRU con C=16 (observado y con tokens barajados).\n\n| prompt | fase | tokens | solapamiento | barajado | LRU C=16 | barajado |\n|---|---|---|---|---|---|---|"
    );
    for p in &i.por_prompt {
        let _ = writeln!(
            m,
            "| {} | {} | {} | {} | {} | {} | {} |",
            p.id,
            p.fase.nombre(),
            p.tokens,
            num(p.solapamiento.valor, 3),
            num(p.solapamiento.base, 3),
            num(p.lru16.valor, 3),
            num(p.lru16.base, 3)
        );
    }
    m
}
