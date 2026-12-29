// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, Local, NaiveDate, Weekday};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::attendance::active_students_basic;
use crate::catalog::{
    campo_color, campo_corto, campo_nombre, nivel_logro_nombre, CAMPOS, CAMPO_TALLER,
};
use crate::classrooms::{get_classroom, get_items, list_classrooms, require_manage_classroom};
use crate::db::{get_periods, get_school, ROL_DIRECTOR, ROL_DOCENTE, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::models::{
    AlertItem, ClassroomAnalytics, DashboardData, DashboardKpis, DistributionSlice,
    FieldHeader, FieldTrend, GradeCell, GroupFieldCell, GroupMatrixRow, Item, ItemAnalytics, Opportunity,
    Pca, Student, StudentAlert, StudentPerformance, UserInfo, WeekAttendance,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct AttCounts {
    pub presentes: i64,
    pub ausentes: i64,
    pub retardos: i64,
    pub justificados: i64,
}

impl AttCounts {
    pub fn total(&self) -> i64 {
        self.presentes + self.ausentes + self.retardos + self.justificados
    }
    pub fn asistidos(&self) -> i64 {
        self.presentes + self.retardos + self.justificados
    }
    pub fn pct(&self) -> Option<f64> {
        let t = self.total();
        if t == 0 {
            None
        } else {
            Some(round1(self.asistidos() as f64 * 100.0 / t as f64))
        }
    }
}

pub fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentAttendance {
    pub presentes: i64,
    pub ausentes: i64,
    pub retardos: i64,
    pub justificados: i64,
    pub total: i64,
    pub pct: Option<f64>,
}

impl From<AttCounts> for StudentAttendance {
    fn from(c: AttCounts) -> Self {
        StudentAttendance {
            presentes: c.presentes,
            ausentes: c.ausentes,
            retardos: c.retardos,
            justificados: c.justificados,
            total: c.total(),
            pct: c.pct(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentPeriodGrades {
    pub periodo: i64,
    pub celdas: Vec<GradeCell>,
    pub promedio: Option<f64>,
    pub pct_logro: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentCard {
    pub student: Student,
    pub classroom: crate::models::Classroom,
    pub items: Vec<Item>,
    pub es_cualitativo: bool,
    pub limites: Option<(i64, i64)>,
    pub periodos: Vec<StudentPeriodGrades>,
    pub asistencia: StudentAttendance,
    pub pca: Option<Pca>,
}

/// Cuenta asistencias por alumno activo de un grupo. Si se dan fechas, limita el rango.
pub fn attendance_counts(
    conn: &Connection,
    classroom_id: i64,
    desde: Option<&str>,
    hasta: Option<&str>,
) -> AppResult<HashMap<i64, AttCounts>> {
    let mut out: HashMap<i64, AttCounts> = HashMap::new();
    let sql = "SELECT r.student_id, r.estado FROM attendance_records r
        JOIN attendance_sessions s ON s.id = r.session_id
        JOIN enrollments e ON e.student_id = r.student_id AND e.classroom_id = s.classroom_id AND e.activo = 1
        WHERE s.classroom_id = ?1 AND r.estado <> 'pendiente'
          AND (?2 IS NULL OR s.fecha >= ?2) AND (?3 IS NULL OR s.fecha <= ?3)";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params![classroom_id, desde, hasta], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (sid, estado) = row?;
        let c = out.entry(sid).or_default();
        match estado.as_str() {
            "presente" => c.presentes += 1,
            "ausente" => c.ausentes += 1,
            "retardo" => c.retardos += 1,
            "justificado" => c.justificados += 1,
            _ => {}
        }
    }
    Ok(out)
}

fn sum_counts(counts: &HashMap<i64, AttCounts>) -> AttCounts {
    let mut total = AttCounts::default();
    for c in counts.values() {
        total.presentes += c.presentes;
        total.ausentes += c.ausentes;
        total.retardos += c.retardos;
        total.justificados += c.justificados;
    }
    total
}

#[derive(Debug, Clone)]
struct GradeRaw {
    student_id: i64,
    item_id: i64,
    periodo: i64,
    calificacion: Option<i64>,
    nivel: Option<String>,
}

fn load_grades(conn: &Connection, classroom_id: i64, periodo: Option<i64>) -> AppResult<Vec<GradeRaw>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT student_id, item_id, periodo, calificacion, nivel FROM grades
         WHERE classroom_id = ?1 AND (?2 IS NULL OR periodo = ?2)",
    )?;
    let rows = stmt.query_map(params![classroom_id, periodo], |r| {
        Ok(GradeRaw {
            student_id: r.get(0)?,
            item_id: r.get(1)?,
            periodo: r.get(2)?,
            calificacion: r.get(3)?,
            nivel: r.get(4)?,
        })
    })?;
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn numeric_tone(avg: f64) -> &'static str {
    if avg >= 8.0 {
        "bien"
    } else if avg >= 6.0 {
        "medio"
    } else {
        "riesgo"
    }
}

fn qual_tone(pct: f64) -> &'static str {
    if pct >= 70.0 {
        "bien"
    } else if pct >= 40.0 {
        "medio"
    } else {
        "riesgo"
    }
}

fn header_for(clave: &str) -> FieldHeader {
    FieldHeader {
        clave: clave.to_string(),
        nombre: campo_nombre(clave),
        corto: campo_corto(clave),
        color: campo_color(clave),
    }
}

fn is_weekday(d: NaiveDate) -> bool {
    !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Tablero principal. `periodo` es 1..3.
pub fn dashboard(conn: &Connection, actor: &UserInfo, periodo: i64) -> AppResult<DashboardData> {
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(AppError::Forbidden("El tablero de desempeño solo está disponible para dirección, subdirección y docentes.".into()));
    }
    if !(1..=3).contains(&periodo) {
        return Err(AppError::BadRequest("Periodo inválido.".into()));
    }
    let school = get_school(conn)?;
    let periods = get_periods(conn)?;
    let periodo_nombre = periods
        .iter()
        .find(|p| p.numero == periodo)
        .map(|p| p.nombre.clone())
        .unwrap_or_else(|| format!("Periodo {periodo}"));
    let all_classrooms = list_classrooms(conn, actor)?;
    let classrooms: Vec<_> = all_classrooms.into_iter().filter(|c| c.activo).collect();
    let today = Local::now().date_naive();
    let today_s = today.format("%Y-%m-%d").to_string();

    // Encabezados de columnas: cuatro campos y, si aplica, talleres de CAM.
    let mut has_taller = false;
    let mut classroom_items: HashMap<i64, Vec<Item>> = HashMap::new();
    for c in &classrooms {
        let items = get_items(conn, c.id)?;
        if items.iter().any(|i| i.campo == CAMPO_TALLER) {
            has_taller = true;
        }
        classroom_items.insert(c.id, items);
    }
    let mut headers: Vec<FieldHeader> = CAMPOS.iter().map(|c| header_for(c.clave)).collect();
    if has_taller {
        headers.push(header_for(CAMPO_TALLER));
    }

    let mut any_numeric = false;
    let mut any_qual = false;
    for c in &classrooms {
        if c.eval_mode == "cualitativa" {
            any_qual = true;
        } else {
            any_numeric = true;
        }
    }
    let unidad = if any_numeric && any_qual {
        "mixto"
    } else if any_qual {
        "porcentaje"
    } else {
        "promedio"
    };

    let mut grupos: Vec<GroupMatrixRow> = Vec::new();
    let mut alerts_all: Vec<AlertItem> = Vec::new();
    let mut student_alerts: Vec<(StudentAlert, String)> = Vec::new();
    let mut opportunities_raw: Vec<(Opportunity, f64)> = Vec::new();
    let mut expected_cells: i64 = 0;
    let mut filled_cells: i64 = 0;
    let mut total_alertas: i64 = 0;

    // Serie de tendencia por campo y periodo.
    let mut trend_acc: HashMap<(String, i64), (Vec<i64>, Vec<String>)> = HashMap::new();

    let today_sessions: HashSet<i64> = {
        let mut stmt = conn.prepare("SELECT classroom_id FROM attendance_sessions WHERE fecha = ?1")?;
        let rows = stmt.query_map(params![today_s], |r| r.get::<_, i64>(0))?;
        let mut set = HashSet::new();
        for r in rows {
            set.insert(r?);
        }
        set
    };

    for c in &classrooms {
        let items = classroom_items.get(&c.id).cloned().unwrap_or_default();
        let items_map: HashMap<i64, &Item> = items.iter().map(|i| (i.id, i)).collect();
        let students = active_students_basic(conn, c.id)?;
        let student_ids: HashSet<i64> = students.iter().map(|s| s.0).collect();
        let grades_sel = load_grades(conn, c.id, Some(periodo))?;
        let grades_all = load_grades(conn, c.id, None)?;
        let att = attendance_counts(conn, c.id, None, None)?;
        let es_cual = c.eval_mode == "cualitativa";

        // Completitud
        let expected = students.len() as i64 * items.len() as i64;
        let mut filled_here = 0i64;
        for g in &grades_sel {
            if student_ids.contains(&g.student_id) && (g.calificacion.is_some() || g.nivel.is_some()) {
                filled_here += 1;
            }
        }
        expected_cells += expected;
        filled_cells += filled_here;

        // Tendencias (todos los periodos)
        for g in &grades_all {
            if !student_ids.contains(&g.student_id) {
                continue;
            }
            let Some(item) = items_map.get(&g.item_id) else { continue };
            let entry = trend_acc.entry((item.campo.clone(), g.periodo)).or_default();
            if let Some(cal) = g.calificacion {
                entry.0.push(cal);
            }
            if let Some(niv) = &g.nivel {
                if !niv.is_empty() {
                    entry.1.push(niv.clone());
                }
            }
        }

        let mut alertas_grupo: i64 = 0;
        let mut add_group_alert = |tipo: &str, severidad: &str, titulo: &str, detalle: &str, cid: i64| {
            alerts_all.push(AlertItem {
                tipo: tipo.into(),
                severidad: severidad.into(),
                titulo: titulo.into(),
                detalle: detalle.into(),
                classroom_id: Some(cid),
                student_id: None,
            });
        };

        if c.teacher_id.is_none() {
            add_group_alert(
                "grupo_sin_docente",
                "alta",
                "Grupo sin docente asignado",
                &format!("{} · asígnalo desde Grupos para que pueda capturar.", c.nombre),
                c.id,
            );
            alertas_grupo += 1;
        }
        if students.is_empty() {
            add_group_alert(
                "grupo_sin_alumnos",
                "media",
                "Grupo sin alumnos",
                &format!("{} · el docente debe dar de alta al grupo en su primer ingreso.", c.nombre),
                c.id,
            );
            alertas_grupo += 1;
        }
        if is_weekday(today) && !today_sessions.contains(&c.id) && !students.is_empty() {
            add_group_alert(
                "sin_asistencia_hoy",
                "media",
                "Sin pase de lista hoy",
                &format!("{} · aún no se registra la asistencia de hoy.", c.nombre),
                c.id,
            );
            alertas_grupo += 1;
        }
        if let Some(exists_open) = today_sessions.contains(&c.id).then(|| {
            conn.query_row(
                "SELECT estado FROM attendance_sessions WHERE classroom_id = ?1 AND fecha = ?2",
                params![c.id, today_s],
                |r| r.get::<_, String>(0),
            )
            .ok()
        }) {
            if exists_open.as_deref() == Some("abierta") {
                add_group_alert(
                    "asistencia_abierta",
                    "baja",
                    "Pase de lista abierto",
                    &format!("{} · guarda y cierra la asistencia de hoy.", c.nombre),
                    c.id,
                );
                alertas_grupo += 1;
            }
        }
        if expected > 0 && filled_here < expected {
            let pct = round1(filled_here as f64 * 100.0 / expected as f64);
            add_group_alert(
                "calificaciones_incompletas",
                if pct < 50.0 { "media" } else { "baja" },
                "Captura de calificaciones incompleta",
                &format!("{} · {pct:.0}% capturado en {}.", c.nombre, periodo_nombre.to_lowercase()),
                c.id,
            );
            alertas_grupo += 1;
        }

        // Celdas por campo.
        let mut celdas = Vec::with_capacity(headers.len());
        for header in &headers {
            let field_items: Vec<&Item> = items.iter().filter(|i| i.campo == header.clave).collect();
            if field_items.is_empty() {
                celdas.push(GroupFieldCell {
                    campo: header.clave.clone(),
                    corto: header.corto.clone(),
                    valor: None,
                    texto: "—".into(),
                    tono: "sin_datos".into(),
                    detalle: "Sin rubros en este campo.".into(),
                });
                continue;
            }
            let field_ids: HashSet<i64> = field_items.iter().map(|i| i.id).collect();
            let mut nums: Vec<i64> = Vec::new();
            let mut levels: Vec<String> = Vec::new();
            for g in &grades_sel {
                if !student_ids.contains(&g.student_id) || !field_ids.contains(&g.item_id) {
                    continue;
                }
                if let Some(cal) = g.calificacion {
                    nums.push(cal);
                }
                if let Some(niv) = &g.nivel {
                    if !niv.is_empty() {
                        levels.push(niv.clone());
                    }
                }
            }
            if es_cual {
                if levels.is_empty() {
                    celdas.push(GroupFieldCell {
                        campo: header.clave.clone(),
                        corto: header.corto.clone(),
                        valor: None,
                        texto: "—".into(),
                        tono: "sin_datos".into(),
                        detalle: "Sin evaluaciones cualitativas capturadas.".into(),
                    });
                } else {
                    let logro = levels.iter().filter(|l| matches!(l.as_str(), "logrado" | "destacado")).count();
                    let pct = round1(logro as f64 * 100.0 / levels.len() as f64);
                    celdas.push(GroupFieldCell {
                        campo: header.clave.clone(),
                        corto: header.corto.clone(),
                        valor: Some(pct),
                        texto: format!("{pct:.0}%"),
                        tono: qual_tone(pct).into(),
                        detalle: format!("{logro} de {} evaluaciones en logrado o destacado.", levels.len()),
                    });
                }
            } else if nums.is_empty() {
                celdas.push(GroupFieldCell {
                    campo: header.clave.clone(),
                    corto: header.corto.clone(),
                    valor: None,
                    texto: "—".into(),
                    tono: "sin_datos".into(),
                    detalle: "Sin calificaciones capturadas.".into(),
                });
            } else {
                let avg = round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64);
                celdas.push(GroupFieldCell {
                    campo: header.clave.clone(),
                    corto: header.corto.clone(),
                    valor: Some(avg),
                    texto: format!("{avg:.1}"),
                    tono: numeric_tone(avg).into(),
                    detalle: format!("{} calificaciones capturadas.", nums.len()),
                });
            }
        }

        // Áreas de oportunidad por rubro.
        for item in &items {
            let mut nums: Vec<i64> = Vec::new();
            let mut levels: Vec<String> = Vec::new();
            for g in &grades_sel {
                if !student_ids.contains(&g.student_id) || g.item_id != item.id {
                    continue;
                }
                if let Some(c) = g.calificacion {
                    nums.push(c);
                }
                if let Some(n) = &g.nivel {
                    if !n.is_empty() {
                        levels.push(n.clone());
                    }
                }
            }
            if es_cual {
                if !levels.is_empty() {
                    let logro = levels.iter().filter(|l| matches!(l.as_str(), "logrado" | "destacado")).count();
                    let pct = round1(logro as f64 * 100.0 / levels.len() as f64);
                    opportunities_raw.push((
                        Opportunity {
                            classroom_id: c.id,
                            classroom_nombre: c.nombre.clone(),
                            item_nombre: item.nombre.clone(),
                            campo: item.campo.clone(),
                            valor: pct,
                            unidad: "porcentaje".into(),
                        },
                        pct / 100.0,
                    ));
                }
            } else if !nums.is_empty() {
                let avg = round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64);
                opportunities_raw.push((
                    Opportunity {
                        classroom_id: c.id,
                        classroom_nombre: c.nombre.clone(),
                        item_nombre: item.nombre.clone(),
                        campo: item.campo.clone(),
                        valor: avg,
                        unidad: "promedio".into(),
                    },
                    avg / 10.0,
                ));
            }
        }

        // Alertas y acompañamiento por alumno.
        let mut by_student: HashMap<i64, Vec<&GradeRaw>> = HashMap::new();
        for g in &grades_sel {
            if student_ids.contains(&g.student_id) {
                by_student.entry(g.student_id).or_default().push(g);
            }
        }
        let umbral_asist = school.alerta_asistencia;
        for (sid, nombres, apellidos) in &students {
            let nombre = format!("{nombres} {apellidos}").trim().to_string();
            let mut motivos: Vec<String> = Vec::new();
            let mut valores: Vec<String> = Vec::new();
            let mut detalle_parts: Vec<String> = Vec::new();
            let mut severidad = "baja";
            let ac = att.get(sid).copied().unwrap_or_default();
            if let Some(pct) = ac.pct() {
                if pct < umbral_asist {
                    motivos.push("Asistencia".into());
                    valores.push(format!("{pct:.0}%"));
                    detalle_parts.push(format!("Asistió {} de {} días (meta {:.0}%).", ac.asistidos(), ac.total(), umbral_asist));
                    if pct < 70.0 {
                        severidad = "alta";
                    } else if severidad != "alta" {
                        severidad = "media";
                    }
                }
            }
            let st_grades = by_student.get(sid).map(|v| v.as_slice()).unwrap_or(&[]);
            if es_cual {
                let mut req_items: Vec<String> = Vec::new();
                for g in st_grades {
                    if g.nivel.as_deref() == Some("requiere_apoyo") {
                        if let Some(item) = items_map.get(&g.item_id) {
                            req_items.push(item.nombre.clone());
                        }
                    }
                }
                if !req_items.is_empty() {
                    motivos.push("Requiere apoyo".into());
                    valores.push(format!("{} rubro(s)", req_items.len()));
                    detalle_parts.push(format!("Requiere apoyo en: {}.", req_items.join(", ")));
                    if severidad == "baja" {
                        severidad = "media";
                    }
                }
            } else {
                let mut vals: Vec<i64> = Vec::new();
                let mut fail_items: Vec<String> = Vec::new();
                for g in st_grades {
                    if let (Some(cal), Some(item)) = (g.calificacion, items_map.get(&g.item_id)) {
                        if item.acreditable {
                            vals.push(cal);
                            if cal < 6 {
                                fail_items.push(item.nombre.clone());
                            }
                        }
                    }
                }
                if !vals.is_empty() {
                    let avg = round1(vals.iter().sum::<i64>() as f64 / vals.len() as f64);
                    if avg < 6.0 || !fail_items.is_empty() {
                        motivos.push("Bajo desempeño".into());
                        valores.push(format!("Prom. {avg:.1}"));
                        if !fail_items.is_empty() {
                            detalle_parts.push(format!("No acreditado en: {}.", fail_items.join(", ")));
                        } else {
                            detalle_parts.push(format!("Promedio de {avg:.1} en rubros acreditables."));
                        }
                        if severidad == "baja" {
                            severidad = "media";
                        }
                    }
                }
            }
            if !motivos.is_empty() {
                alertas_grupo += 1;
                let sa = StudentAlert {
                    student_id: *sid,
                    classroom_id: c.id,
                    classroom_nombre: c.nombre.clone(),
                    nombre: nombre.clone(),
                    motivo: motivos.join(" · "),
                    valor: valores.join(" · "),
                    detalle: detalle_parts.join(" "),
                };
                student_alerts.push((sa, severidad.to_string()));
                alerts_all.push(AlertItem {
                    tipo: "alumno".into(),
                    severidad: severidad.into(),
                    titulo: nombre,
                    detalle: format!("{} · {}", c.nombre, detalle_parts.join(" ")),
                    classroom_id: Some(c.id),
                    student_id: Some(*sid),
                });
            }
        }

        total_alertas += alertas_grupo;
        let att_total = sum_counts(&att);
        let asistencia_pct = if att_total.total() > 0 { att_total.pct() } else { None };

        grupos.push(GroupMatrixRow {
            classroom_id: c.id,
            nombre: c.nombre.clone(),
            nivel: c.nivel.clone(),
            nivel_nombre: crate::catalog::nivel_nombre(&c.nivel).to_string(),
            eval_mode: c.eval_mode.clone(),
            students_count: c.students_count,
            asistencia_pct,
            celdas,
            alertas: alertas_grupo,
        });
    }

    // Serie de tendencia por campo/periodo.
    let mut tendencia: Vec<FieldTrend> = Vec::new();
    for header in &headers {
        let mut puntos = Vec::new();
        for p in 1..=3i64 {
            let val = if let Some((nums, levels)) = trend_acc.get(&(header.clave.clone(), p)) {
                if !nums.is_empty() {
                    Some(round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64))
                } else if !levels.is_empty() {
                    let logro = levels.iter().filter(|l| matches!(l.as_str(), "logrado" | "destacado")).count();
                    Some(round1(logro as f64 * 100.0 / levels.len() as f64))
                } else {
                    None
                }
            } else {
                None
            };
            puntos.push(val);
        }
        tendencia.push(FieldTrend {
            campo: header.clave.clone(),
            nombre: header.nombre.clone(),
            puntos,
        });
    }

    // Asistencia por semana (últimas 4 semanas, lunes a domingo).
    let week_start = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let mut asistencia_semanal = Vec::new();
    for w in (0..4).rev() {
        let ini = week_start - Duration::days(7 * w);
        let fin = ini + Duration::days(6);
        let mut pct_vals: Vec<f64> = Vec::new();
        for c in &classrooms {
            let rows = {
                let mut stmt = conn.prepare(
                    "SELECT r.estado FROM attendance_records r JOIN attendance_sessions s ON s.id = r.session_id
                     JOIN enrollments e ON e.student_id = r.student_id AND e.classroom_id = s.classroom_id AND e.activo = 1
                     WHERE s.classroom_id = ?1 AND s.fecha BETWEEN ?2 AND ?3 AND r.estado <> 'pendiente'",
                )?;
                let mapped = stmt.query_map(
                    params![c.id, ini.format("%Y-%m-%d").to_string(), fin.format("%Y-%m-%d").to_string()],
                    |r| r.get::<_, String>(0),
                )?;
                let mut v = Vec::new();
                for x in mapped {
                    v.push(x?);
                }
                v
            };
            let total = rows.len() as i64;
            if total > 0 {
                let asist = rows.iter().filter(|e| matches!(e.as_str(), "presente" | "retardo" | "justificado")).count() as f64;
                pct_vals.push(asist * 100.0 / total as f64);
            }
        }
        let porcentaje = if pct_vals.is_empty() {
            None
        } else {
            Some(round1(pct_vals.iter().sum::<f64>() / pct_vals.len() as f64))
        };
        asistencia_semanal.push(WeekAttendance {
            etiqueta: format!("Sem {}", 4 - w),
            porcentaje,
        });
    }

    // Áreas de oportunidad.
    opportunities_raw.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let areas_oportunidad: Vec<Opportunity> = opportunities_raw.into_iter().take(8).map(|(o, _)| o).collect();

    // A quién falta: ordenar por severidad y luego por valor.
    student_alerts.sort_by(|a, b| {
        let rank = |s: &str| match s {
            "alta" => 0,
            "media" => 1,
            _ => 2,
        };
        rank(&a.1)
            .cmp(&rank(&b.1))
            .then_with(|| a.0.nombre.cmp(&b.0.nombre))
    });
    let a_quien_falta: Vec<StudentAlert> = student_alerts.iter().take(12).map(|(s, _)| s.clone()).collect();

    let grupos_total = classrooms.len() as i64;
    let grupos_listos = classrooms
        .iter()
        .filter(|c| c.teacher_id.is_some() && c.students_count > 0)
        .count() as i64;
    let captura_pct = if expected_cells > 0 {
        round1(filled_cells as f64 * 100.0 / expected_cells as f64)
    } else {
        0.0
    };
    let accessible_ids: HashSet<i64> = classrooms.iter().map(|c| c.id).collect();
    let sesiones_hoy = today_sessions.iter().filter(|id| accessible_ids.contains(id)).count() as i64;
    let reportes_periodo: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM audit_log WHERE accion LIKE 'reporte_%' AND detalle LIKE ?1",
            params![format!("%periodo={periodo}%")],
            |r| r.get(0),
        )
        .unwrap_or(0);

    alerts_all.sort_by_key(|a| match a.severidad.as_str() {
        "alta" => 0,
        "media" => 1,
        _ => 2,
    });

    Ok(DashboardData {
        periodo,
        periodo_nombre,
        unidad: unidad.into(),
        kpis: DashboardKpis {
            grupos_total,
            grupos_listos,
            captura_calificaciones_pct: captura_pct,
            sesiones_hoy,
            grupos_con_asistencia_hoy: sesiones_hoy,
            alertas: total_alertas,
            reportes_periodo,
        },
        grupos,
        campos: headers,
        tendencia,
        asistencia_semanal,
        alertas: alerts_all.into_iter().take(24).collect(),
        areas_oportunidad,
        a_quien_falta,
    })
}

/// Analítica detallada de un grupo.
pub fn classroom_analytics(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    periodo: i64,
) -> AppResult<ClassroomAnalytics> {
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(AppError::Forbidden("Sin permiso para consultar la analítica del grupo.".into()));
    }
    if !(1..=3).contains(&periodo) {
        return Err(AppError::BadRequest("Periodo inválido.".into()));
    }
    let classroom = get_classroom(conn, classroom_id)?;
    if actor.rol == ROL_DOCENTE {
        require_manage_classroom(actor, &classroom)?;
    } else if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR) {
        return Err(AppError::Forbidden("Sin permiso.".into()));
    }
    let school = get_school(conn)?;
    let periods = get_periods(conn)?;
    let periodo_nombre = periods
        .iter()
        .find(|p| p.numero == periodo)
        .map(|p| p.nombre.clone())
        .unwrap_or_else(|| format!("Periodo {periodo}"));
    let items = get_items(conn, classroom_id)?;
    let students = active_students_basic(conn, classroom_id)?;
    let student_ids: HashSet<i64> = students.iter().map(|s| s.0).collect();
    let grades = load_grades(conn, classroom_id, Some(periodo))?;
    let att = attendance_counts(conn, classroom_id, None, None)?;
    let es_cual = classroom.eval_mode == "cualitativa";

    let mut grades_by_item: HashMap<i64, Vec<&GradeRaw>> = HashMap::new();
    let mut grades_by_student: HashMap<i64, Vec<&GradeRaw>> = HashMap::new();
    for g in &grades {
        if !student_ids.contains(&g.student_id) {
            continue;
        }
        grades_by_item.entry(g.item_id).or_default().push(g);
        grades_by_student.entry(g.student_id).or_default().push(g);
    }
    let items_map: HashMap<i64, &Item> = items.iter().map(|i| (i.id, i)).collect();

    let mut item_analytics = Vec::with_capacity(items.len());
    for item in &items {
        let gs = grades_by_item.get(&item.id).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut slices = Vec::new();
        if es_cual {
            let mut counts = [0i64; 4];
            let order = ["requiere_apoyo", "en_proceso", "logrado", "destacado"];
            let colors = ["#d9534f", "#e0a23a", "#2f9e7a", "#3b82c4"];
            for g in gs {
                if let Some(n) = g.nivel.as_deref() {
                    if let Some(ix) = order.iter().position(|x| *x == n) {
                        counts[ix] += 1;
                    }
                }
            }
            for (ix, key) in order.iter().enumerate() {
                if counts[ix] > 0 {
                    slices.push(DistributionSlice {
                        etiqueta: nivel_logro_nombre(key).to_string(),
                        cantidad: counts[ix],
                        color: colors[ix].into(),
                    });
                }
            }
            let total: i64 = counts.iter().sum();
            let pct = if total > 0 {
                Some(round1((counts[2] + counts[3]) as f64 * 100.0 / total as f64))
            } else {
                None
            };
            item_analytics.push(ItemAnalytics {
                item_id: item.id,
                clave: item.clave.clone(),
                nombre: item.nombre.clone(),
                campo: item.campo.clone(),
                tipo: item.tipo.clone(),
                acreditable: item.acreditable,
                es_numerico: false,
                promedio: None,
                pct_logro: pct,
                distribucion: slices,
            });
        } else {
            let nums: Vec<i64> = gs.iter().filter_map(|g| g.calificacion).collect();
            let mut buckets = [0i64; 4];
            for n in &nums {
                let ix = if *n >= 9 {
                    0
                } else if *n >= 8 {
                    1
                } else if *n >= 6 {
                    2
                } else {
                    3
                };
                buckets[ix] += 1;
            }
            let labels = ["Excelente (9–10)", "Bueno (8)", "En desarrollo (6–7)", "Requiere apoyo (5)"];
            let colors = ["#2f9e7a", "#7ab648", "#e0a23a", "#d9534f"];
            for ix in 0..4 {
                if buckets[ix] > 0 {
                    slices.push(DistributionSlice {
                        etiqueta: labels[ix].into(),
                        cantidad: buckets[ix],
                        color: colors[ix].into(),
                    });
                }
            }
            let promedio = if nums.is_empty() {
                None
            } else {
                Some(round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64))
            };
            item_analytics.push(ItemAnalytics {
                item_id: item.id,
                clave: item.clave.clone(),
                nombre: item.nombre.clone(),
                campo: item.campo.clone(),
                tipo: item.tipo.clone(),
                acreditable: item.acreditable,
                es_numerico: true,
                promedio,
                pct_logro: None,
                distribucion: slices,
            });
        }
    }

    let threshold_att = school.alerta_asistencia;
    let mut perfiles = Vec::with_capacity(students.len());
    for (sid, nombres, apellidos) in &students {
        let gs = grades_by_student.get(sid).map(|v| v.as_slice()).unwrap_or(&[]);
        let ac = att.get(sid).copied().unwrap_or_default();
        let asistencia_pct = ac.pct();
        let mut motivos: Vec<String> = Vec::new();
        let mut promedio = None;
        let mut pct_logro = None;
        let mut en_riesgo = false;
        if let Some(p) = asistencia_pct {
            if p < threshold_att {
                motivos.push(format!("Asistencia {:.0}%", p));
                en_riesgo = true;
            }
        }
        if es_cual {
            let mut total = 0i64;
            let mut logro = 0i64;
            let mut req = 0i64;
            for g in gs {
                if let Some(n) = g.nivel.as_deref() {
                    total += 1;
                    if matches!(n, "logrado" | "destacado") {
                        logro += 1;
                    }
                    if n == "requiere_apoyo" {
                        req += 1;
                    }
                }
            }
            if total > 0 {
                let p = round1(logro as f64 * 100.0 / total as f64);
                pct_logro = Some(p);
                if p < 50.0 {
                    motivos.push(format!("Logro {:.0}%", p));
                    en_riesgo = true;
                }
            }
            if req > 0 {
                motivos.push(format!("{req} rubro(s) con requiere apoyo"));
                en_riesgo = true;
            }
        } else {
            let nums: Vec<i64> = gs
                .iter()
                .filter(|g| {
                    g.calificacion.is_some()
                        && items_map.get(&g.item_id).map(|i| i.acreditable).unwrap_or(true)
                })
                .filter_map(|g| g.calificacion)
                .collect();
            if !nums.is_empty() {
                let avg = round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64);
                promedio = Some(avg);
                if avg < 6.0 {
                    motivos.push(format!("Promedio {avg:.1}"));
                    en_riesgo = true;
                }
            }
            let failing = gs
                .iter()
                .filter(|g| {
                    items_map.get(&g.item_id).map(|i| i.acreditable).unwrap_or(true)
                        && g.calificacion.map(|c| c < 6).unwrap_or(false)
                })
                .count();
            if failing > 0 {
                motivos.push(format!("{failing} rubro(s) por debajo de 6"));
                en_riesgo = true;
            }
        }
        perfiles.push(StudentPerformance {
            student_id: *sid,
            nombre: format!("{nombres} {apellidos}").trim().to_string(),
            promedio,
            pct_logro,
            asistencia_pct,
            en_riesgo,
            motivos,
        });
    }
    perfiles.sort_by(|a, b| b.en_riesgo.cmp(&a.en_riesgo).then_with(|| a.nombre.cmp(&b.nombre)));

    let att_total = sum_counts(&att);
    Ok(ClassroomAnalytics {
        periodo,
        periodo_nombre,
        students_count: students.len() as i64,
        asistencia_pct: if att_total.total() > 0 { att_total.pct() } else { None },
        items: item_analytics,
        estudiantes: perfiles,
        classroom,
    })
}

/// Ficha académica completa de un alumno (para su perfil y reporte individual).
pub fn student_card(conn: &Connection, actor: &UserInfo, student_id: i64) -> AppResult<StudentCard> {
    let student = crate::students::get_student(conn, actor, student_id)?;
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(AppError::Forbidden("Sin permiso para consultar la ficha académica del alumno.".into()));
    }
    let Some(cid) = student.classroom_id else {
        return Err(AppError::NotFound("El alumno no tiene grupo asignado.".into()));
    };
    let classroom = get_classroom(conn, cid)?;
    if actor.rol == ROL_DOCENTE {
        require_manage_classroom(actor, &classroom)?;
    } else if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR) {
        return Err(AppError::Forbidden("Sin permiso.".into()));
    }
    let items = get_items(conn, cid)?;
    let es_cual = classroom.eval_mode == "cualitativa";
    let mut periodos = Vec::new();
    for periodo in 1..=3i64 {
        let mut map: HashMap<i64, (Option<i64>, Option<String>, String)> = HashMap::new();
        let mut stmt = conn.prepare(
            "SELECT item_id, calificacion, nivel, observacion FROM grades
             WHERE classroom_id = ?1 AND student_id = ?2 AND periodo = ?3",
        )?;
        let rows = stmt.query_map(params![cid, student_id, periodo], |r| {
            Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
        })?;
        for row in rows {
            let (item_id, val) = row?;
            map.insert(item_id, val);
        }
        let mut celdas = Vec::with_capacity(items.len());
        let mut nums = Vec::new();
        let mut total_lv = 0i64;
        let mut logro = 0i64;
        for item in &items {
            let (cal, nivel, obs) = map.get(&item.id).cloned().unwrap_or((None, None, String::new()));
            if let Some(c) = cal {
                nums.push(c);
            }
            if let Some(n) = &nivel {
                if !n.is_empty() {
                    total_lv += 1;
                    if matches!(n.as_str(), "logrado" | "destacado") {
                        logro += 1;
                    }
                }
            }
            celdas.push(GradeCell {
                item_id: item.id,
                calificacion: cal,
                nivel,
                observacion: obs,
            });
        }
        let promedio = if !es_cual && !nums.is_empty() {
            Some(round1(nums.iter().sum::<i64>() as f64 / nums.len() as f64))
        } else {
            None
        };
        let pct_logro = if es_cual && total_lv > 0 {
            Some(round1(logro as f64 * 100.0 / total_lv as f64))
        } else {
            None
        };
        periodos.push(StudentPeriodGrades {
            periodo,
            celdas,
            promedio,
            pct_logro,
        });
    }
    let att = attendance_counts(conn, cid, None, None)?;
    let asistencia = StudentAttendance::from(att.get(&student_id).copied().unwrap_or_default());
    let pca = student.pca.clone();
    let limites = crate::catalog::limites_numericos(&classroom.nivel, classroom.grado, &classroom.eval_mode);
    Ok(StudentCard {
        student,
        classroom,
        items,
        es_cualitativo: es_cual,
        limites,
        periodos,
        asistencia,
        pca,
    })
}
