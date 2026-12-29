// SPDX-License-Identifier: GPL-3.0-or-later
//! Catálogo curricular basado en el Plan de Estudio 2022 y el Acuerdo 10/09/23.
//!
//! - Preescolar (Fase 2): cuatro campos formativos, evaluación cualitativa.
//! - Primaria (Fases 3–5): cuatro campos; por defecto la boleta es por campo,
//!   con opción de desglose por asignaturas configurable por el plantel.
//! - Secundaria (Fase 6): disciplinas agrupadas en los cuatro campos.
//! - CAM: evaluación cualitativa por campos y/o talleres, con PCA por alumno.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CampoDef {
    pub clave: &'static str,
    pub nombre: &'static str,
    pub corto: &'static str,
    pub color: &'static str,
}

pub const CAMPOS: [CampoDef; 4] = [
    CampoDef { clave: "lenguajes", nombre: "Lenguajes", corto: "Leng.", color: "#3b82c4" },
    CampoDef { clave: "saberes", nombre: "Saberes y Pensamiento Científico", corto: "Saberes", color: "#e08a2e" },
    CampoDef { clave: "etica", nombre: "Ética, Naturaleza y Sociedades", corto: "Ética", color: "#7c6bd6" },
    CampoDef { clave: "humano", nombre: "De lo Humano y lo Comunitario", corto: "Humano", color: "#2f9e7a" },
];

pub const CAMPO_TALLER: &str = "taller";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurriculumItemDef {
    pub clave: String,
    pub nombre: String,
    pub campo: String,
    /// `campo`, `disciplina` o `taller`.
    pub tipo: String,
    pub acreditable: bool,
}

pub const NIVELES_LOGRO: [(&str, &str); 4] = [
    ("requiere_apoyo", "Requiere apoyo"),
    ("en_proceso", "En proceso"),
    ("logrado", "Logrado"),
    ("destacado", "Destacado"),
];

pub const ESTADOS_ASISTENCIA: [(&str, &str); 5] = [
    ("pendiente", "Pendiente"),
    ("presente", "Presente"),
    ("ausente", "Ausente"),
    ("retardo", "Retardo"),
    ("justificado", "Justificado"),
];

pub fn es_campo_conceptual(clave: &str) -> bool {
    CAMPOS.iter().any(|c| c.clave == clave)
}

pub fn campo_nombre(clave: &str) -> String {
    if clave == CAMPO_TALLER {
        return "Formación para la Vida y el Trabajo".into();
    }
    CAMPOS
        .iter()
        .find(|c| c.clave == clave)
        .map(|c| c.nombre.to_string())
        .unwrap_or_else(|| clave.to_string())
}

pub fn campo_corto(clave: &str) -> String {
    if clave == CAMPO_TALLER {
        return "Talleres".into();
    }
    CAMPOS
        .iter()
        .find(|c| c.clave == clave)
        .map(|c| c.corto.to_string())
        .unwrap_or_else(|| clave.to_string())
}

pub fn campo_color(clave: &str) -> String {
    if clave == CAMPO_TALLER {
        return "#b05a8a".into();
    }
    CAMPOS
        .iter()
        .find(|c| c.clave == clave)
        .map(|c| c.color.to_string())
        .unwrap_or_else(|| "#667085".into())
}

pub fn es_nivel_valido(nivel: &str) -> bool {
    matches!(nivel, "inicial" | "preescolar" | "primaria" | "secundaria" | "formacion_trabajo")
}

pub fn nivel_nombre(nivel: &str) -> &'static str {
    match nivel {
        "inicial" => "Educación Inicial",
        "preescolar" => "Preescolar",
        "primaria" => "Primaria",
        "secundaria" => "Secundaria",
        "formacion_trabajo" => "Formación para la Vida y el Trabajo",
        _ => "Nivel no especificado",
    }
}

pub fn tipo_plantel_nombre(tipo: &str, cam_tipo: Option<&str>) -> String {
    match tipo {
        "preescolar" => "Preescolar".into(),
        "primaria" => "Primaria".into(),
        "secundaria" => "Secundaria".into(),
        "cam" => match cam_tipo {
            Some("basico") => "Centro de Atención Múltiple Básico".into(),
            Some("basico_fpt") => "CAM Básico con Formación para el Trabajo".into(),
            Some("laboral") => "CAM Laboral".into(),
            _ => "Centro de Atención Múltiple".into(),
        },
        _ => tipo.to_string(),
    }
}

/// Fase de aprendizaje del Plan 2022 (0 para Formación para el Trabajo).
pub fn fase_de(nivel: &str, grado: i64) -> i64 {
    match nivel {
        "inicial" => 1,
        "preescolar" => 2,
        "primaria" => match grado {
            1 | 2 => 3,
            3 | 4 => 4,
            5 | 6 => 5,
            _ => 3,
        },
        "secundaria" => 6,
        _ => 0,
    }
}

pub fn grados_de(nivel: &str) -> Vec<i64> {
    match nivel {
        "preescolar" | "secundaria" => vec![1, 2, 3],
        "primaria" => vec![1, 2, 3, 4, 5, 6],
        _ => vec![0],
    }
}

pub fn eval_mode_permitido(tipo_plantel: &str, eval_mode: &str) -> bool {
    match tipo_plantel {
        "cam" => eval_mode == "cualitativa",
        "preescolar" => eval_mode == "cualitativa",
        "primaria" => matches!(eval_mode, "numerico_campos" | "numerico_asignaturas"),
        "secundaria" => eval_mode == "numerico_asignaturas",
        _ => false,
    }
}

/// Modalidad de evaluación por defecto según el tipo de plantel y nivel del aula.
pub fn default_eval_mode(tipo_plantel: &str, _nivel: &str, primaria_eval_mode: &str) -> &'static str {
    match tipo_plantel {
        "cam" | "preescolar" => "cualitativa",
        "primaria" => {
            if primaria_eval_mode == "asignaturas" {
                "numerico_asignaturas"
            } else {
                "numerico_campos"
            }
        }
        "secundaria" => "numerico_asignaturas",
        _ => "cualitativa",
    }
}

/// Escala numérica oficial (mínima, máxima). `None` si la evaluación es cualitativa.
pub fn limites_numericos(nivel: &str, grado: i64, eval_mode: &str) -> Option<(i64, i64)> {
    if !eval_mode.starts_with("numerico") {
        return None;
    }
    if nivel == "primaria" && grado == 1 {
        Some((6, 10))
    } else {
        Some((5, 10))
    }
}

fn slugify(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut last_dash = false;
    for ch in lower.chars() {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            'ñ' => Some('n'),
            c if c.is_ascii_alphanumeric() => Some(c),
            _ => None,
        };
        match mapped {
            Some(c) => {
                out.push(c);
                last_dash = false;
            }
            None if !last_dash && !out.is_empty() => {
                out.push('_');
                last_dash = true;
            }
            _ => {}
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "taller".into()
    } else {
        trimmed
    }
}

pub fn taller_clave(nombre: &str, usadas: &mut Vec<String>) -> String {
    let base = format!("taller_{}", slugify(nombre));
    let mut candidate = base.clone();
    let mut n = 2;
    while usadas.contains(&candidate) {
        candidate = format!("{base}_{n}");
        n += 1;
    }
    usadas.push(candidate.clone());
    candidate
}

fn item(clave: &str, nombre: &str, campo: &str, tipo: &str, acreditable: bool) -> CurriculumItemDef {
    CurriculumItemDef {
        clave: clave.into(),
        nombre: nombre.into(),
        campo: campo.into(),
        tipo: tipo.into(),
        acreditable,
    }
}

fn cuatro_campos() -> Vec<CurriculumItemDef> {
    CAMPOS
        .iter()
        .map(|c| item(c.clave, c.nombre, c.clave, "campo", true))
        .collect()
}

fn asignaturas_primaria() -> Vec<CurriculumItemDef> {
    vec![
        item("esp", "Español", "lenguajes", "disciplina", true),
        item("ing", "Inglés", "lenguajes", "disciplina", true),
        item("art", "Artes", "lenguajes", "disciplina", true),
        item("mat", "Matemáticas", "saberes", "disciplina", true),
        item("ciencias", "Ciencias Naturales", "saberes", "disciplina", true),
        item("fce", "Formación Cívica y Ética", "etica", "disciplina", true),
        item("geo", "Geografía", "etica", "disciplina", true),
        item("hist", "Historia", "etica", "disciplina", true),
        item("ef", "Educación Física", "humano", "disciplina", true),
        item("ses", "Educación Socioemocional/Tutoría", "humano", "disciplina", false),
    ]
}

/// Disciplinas de secundaria por grado, conforme a la estructura del Acuerdo 10/09/23.
fn asignaturas_secundaria(grado: i64) -> Vec<CurriculumItemDef> {
    let mut v = vec![
        item("esp", "Español", "lenguajes", "disciplina", true),
        item("ing", "Inglés", "lenguajes", "disciplina", true),
        item("art", "Artes", "lenguajes", "disciplina", true),
        item("mat", "Matemáticas", "saberes", "disciplina", true),
    ];
    match grado {
        2 => v.push(item("fis", "Física", "saberes", "disciplina", true)),
        3 => v.push(item("qui", "Química", "saberes", "disciplina", true)),
        _ => v.push(item("bio", "Biología", "saberes", "disciplina", true)),
    }
    if grado == 1 {
        v.push(item("geo", "Geografía", "etica", "disciplina", true));
    }
    v.push(item("hist", "Historia", "etica", "disciplina", true));
    v.push(item("fce", "Formación Cívica y Ética", "etica", "disciplina", true));
    v.push(item("tec", "Tecnología", "humano", "disciplina", true));
    v.push(item("ef", "Educación Física", "humano", "disciplina", true));
    // No se considera para acreditación ni promoción (Acuerdo 10/09/23, art. 9).
    v.push(item("ses", "Educación Socioemocional/Tutoría", "humano", "disciplina", false));
    v
}

fn talleres_items(talleres: &[String], usadas: &mut Vec<String>) -> Vec<CurriculumItemDef> {
    let mut out = Vec::new();
    for t in talleres {
        let nombre = t.trim();
        if nombre.is_empty() {
            continue;
        }
        let clave = taller_clave(nombre, usadas);
        out.push(item(&clave, nombre, CAMPO_TALLER, "taller", true));
    }
    out
}

/// Construye los ítems evaluables de un aula.
pub fn curriculum_for(
    tipo_plantel: &str,
    nivel: &str,
    grado: i64,
    eval_mode: &str,
    talleres: &[String],
) -> Vec<CurriculumItemDef> {
    let mut usadas: Vec<String> = Vec::new();
    match eval_mode {
        "numerico_campos" => cuatro_campos(),
        "numerico_asignaturas" => {
            if nivel == "secundaria" {
                asignaturas_secundaria(grado)
            } else {
                asignaturas_primaria()
            }
        }
        _ => {
            // Cualitativa (preescolar, CAM, inicial o Formación para el Trabajo).
            if nivel == "formacion_trabajo" {
                let mut out = talleres_items(talleres, &mut usadas);
                if out.is_empty() {
                    let clave = taller_clave("Formación para la Vida y el Trabajo", &mut usadas);
                    out.push(item(
                        &clave,
                        "Formación para la Vida y el Trabajo",
                        CAMPO_TALLER,
                        "taller",
                        true,
                    ));
                }
                out
            } else {
                usadas.extend(CAMPOS.iter().map(|c| c.clave.to_string()));
                let mut out = cuatro_campos();
                if tipo_plantel == "cam" {
                    out.extend(talleres_items(talleres, &mut usadas));
                }
                out
            }
        }
    }
}

pub fn nivel_logro_nombre(nivel: &str) -> &'static str {
    NIVELES_LOGRO
        .iter()
        .find(|(k, _)| *k == nivel)
        .map(|(_, v)| *v)
        .unwrap_or("Sin dato")
}

pub fn nivel_logro_indice(nivel: &str) -> i64 {
    match nivel {
        "requiere_apoyo" => 1,
        "en_proceso" => 2,
        "logrado" => 3,
        "destacado" => 4,
        _ => 0,
    }
}

/// Opciones para el asistente de configuración inicial y pantallas de administración.
pub fn catalog_json() -> Value {
    json!({
        "tipos_plantel": [
            {"id":"preescolar","nombre":"Preescolar","descripcion":"Fase 2 · 1.º a 3.º de preescolar · evaluación cualitativa por campos formativos."},
            {"id":"primaria","nombre":"Primaria","descripcion":"Fases 3 a 5 · 1.º a 6.º · boleta por campos formativos (con opción de desglose por asignaturas)."},
            {"id":"secundaria","nombre":"Secundaria","descripcion":"Fase 6 · 1.º a 3.º · evaluación numérica por disciplina (5 a 10)."},
            {"id":"cam","nombre":"Centro de Atención Múltiple (CAM)","descripcion":"Educación especial escolarizada: inicial, preescolar, primaria, secundaria y formación para la vida y el trabajo."}
        ],
        "cam_tipos": [
            {"id":"basico","nombre":"CAM Básico","descripcion":"Educación inicial, preescolar, primaria y/o secundaria."},
            {"id":"basico_fpt","nombre":"CAM Básico con Formación para el Trabajo","descripcion":"Niveles de educación básica y además formación laboral."},
            {"id":"laboral","nombre":"CAM Laboral","descripcion":"Formación para la vida y el trabajo (talleres)."}
        ],
        "modalidades": [
            {"id":"escolarizado","nombre":"Escolarizado"},
            {"id":"no_escolarizado","nombre":"No escolarizado"},
            {"id":"mixto","nombre":"Mixto"}
        ],
        "turnos": [
            {"id":"matutino","nombre":"Matutino"},
            {"id":"vespertino","nombre":"Vespertino"},
            {"id":"nocturno","nombre":"Nocturno"},
            {"id":"discontinuo","nombre":"Discontinuo"},
            {"id":"mixto","nombre":"Mixto"}
        ],
        "niveles": [
            {"id":"inicial","nombre":"Educación Inicial","grados":[0],"fases":[1]},
            {"id":"preescolar","nombre":"Preescolar","grados":[1,2,3],"fases":[2]},
            {"id":"primaria","nombre":"Primaria","grados":[1,2,3,4,5,6],"fases":[3,4,5]},
            {"id":"secundaria","nombre":"Secundaria","grados":[1,2,3],"fases":[6]},
            {"id":"formacion_trabajo","nombre":"Formación para la Vida y el Trabajo","grados":[0],"fases":[0]}
        ],
        "niveles_por_tipo": {
            "preescolar": ["preescolar"],
            "primaria": ["primaria"],
            "secundaria": ["secundaria"],
            "cam": ["inicial","preescolar","primaria","secundaria","formacion_trabajo"]
        },
        "grados_por_nivel": {
            "inicial": [0], "preescolar": [1,2,3], "primaria": [1,2,3,4,5,6],
            "secundaria": [1,2,3], "formacion_trabajo": [0]
        },
        "campos": CAMPOS.iter().map(|c| json!({"clave":c.clave,"nombre":c.nombre,"corto":c.corto,"color":c.color})).collect::<Vec<_>>(),
        "niveles_logro": NIVELES_LOGRO.iter().map(|(k,v)| json!({"id":k,"nombre":v})).collect::<Vec<_>>(),
        "estados_asistencia": ESTADOS_ASISTENCIA.iter().map(|(k,v)| json!({"id":k,"nombre":v})).collect::<Vec<_>>(),
        "reglas": {
            "preescolar": "Sin calificaciones numéricas. Observaciones y sugerencias por campo formativo en cada periodo.",
            "primaria_1": "Escala numérica de 6 a 10 por campo formativo; acredita por cursar el grado.",
            "primaria_2_6": "Escala numérica de 5 a 10 por campo formativo; acredita con promedio final mínimo de 6.",
            "secundaria": "Escala de 5 a 10 por disciplina; promedio final mínimo de 6 por disciplina. Hasta 4 disciplinas no acreditadas permiten regularización.",
            "cam": "Evaluación cualitativa por campos y/o talleres, con Propuesta Curricular Adaptada (PCA) individual."
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preescolar_es_cualitativa() {
        let items = curriculum_for("preescolar", "preescolar", 2, "cualitativa", &[]);
        assert_eq!(items.len(), 4);
        assert!(items.iter().all(|i| i.tipo == "campo"));
        assert!(limites_numericos("preescolar", 2, "cualitativa").is_none());
    }

    #[test]
    fn secundaria_tiene_disciplinas_por_grado() {
        let i1 = curriculum_for("secundaria", "secundaria", 1, "numerico_asignaturas", &[]);
        assert!(i1.iter().any(|i| i.clave == "geo"));
        assert!(i1.iter().any(|i| i.clave == "bio"));
        assert!(!i1.iter().any(|i| i.clave == "fis"));
        let i2 = curriculum_for("secundaria", "secundaria", 2, "numerico_asignaturas", &[]);
        assert!(!i2.iter().any(|i| i.clave == "geo"));
        assert!(i2.iter().any(|i| i.clave == "fis"));
        assert_eq!(i2.iter().find(|i| i.clave == "ses").unwrap().acreditable, false);
        let i3 = curriculum_for("secundaria", "secundaria", 3, "numerico_asignaturas", &[]);
        assert!(i3.iter().any(|i| i.clave == "qui"));
    }

    #[test]
    fn cam_talleres_y_formacion_trabajo() {
        let items = curriculum_for("cam", "primaria", 3, "cualitativa", &["Panadería".into(), "Huerto".into()]);
        assert_eq!(items.iter().filter(|i| i.tipo == "campo").count(), 4);
        assert_eq!(items.iter().filter(|i| i.tipo == "taller").count(), 2);
        assert!(items.iter().any(|i| i.nombre == "Panadería"));
        let fpt = curriculum_for("cam", "formacion_trabajo", 0, "cualitativa", &[]);
        assert_eq!(fpt.len(), 1);
        assert_eq!(fpt[0].campo, CAMPO_TALLER);
    }

    #[test]
    fn escalas_oficiales() {
        assert_eq!(limites_numericos("primaria", 1, "numerico_campos"), Some((6, 10)));
        assert_eq!(limites_numericos("primaria", 2, "numerico_campos"), Some((5, 10)));
        assert_eq!(limites_numericos("secundaria", 1, "numerico_asignaturas"), Some((5, 10)));
    }
}
