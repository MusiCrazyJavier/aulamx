// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashMap;

use chrono::{Duration, Local};
use printpdf::{
    BuiltinFont, Color, Line, LinePoint, Mm, Op, PaintMode, PdfDocument, PdfFontHandle, PdfPage, PdfSaveOptions,
    Point, Pt, Rect, Rgb, TextItem,
};
use rusqlite::{params, Connection};
use rust_xlsxwriter::{Color as XColor, Format, FormatAlign, FormatBorder, Workbook};

use crate::analytics::{attendance_counts, classroom_analytics, round1, AttCounts};
use crate::catalog::{campo_nombre, nivel_logro_nombre, nivel_nombre, NIVELES_LOGRO};
use crate::classrooms::{get_classroom, require_view_classroom};
use crate::db::{audit, get_periods, get_school, today_local, validate_date, ROL_DIRECTOR, ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::grades::get_grades;
use crate::models::{
    Classroom, Item, ItemAnalytics, Period, ReportFile, ReportHistoryRow, ReportRequest, SchoolConfig, StudentGrades, UserInfo,
};

type GradeMap = HashMap<(i64, i64, i64), (Option<i64>, Option<String>, String)>;

const CONTENT_TYPE_PDF: &str = "application/pdf";
const CONTENT_TYPE_XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

/// Sustituye caracteres fuera de Windows-1252 por equivalentes imprimibles.
fn pdf_safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\n' | '\r' | '\t' => out.push(' '),
            '→' => out.push_str("->"),
            '←' => out.push_str("<-"),
            '✓' => out.push_str("OK"),
            '≥' => out.push_str(">="),
            '≤' => out.push_str("<="),
            '≠' => out.push_str("!="),
            '…' => out.push_str("..."),
            '•' => out.push('-'),
            '“' | '”' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '–' | '—' => out.push('-'),
            c if (c as u32) <= 0xFF => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn text_width_mm(s: &str, size_pt: f32, bold: bool) -> f32 {
    // Aproximación algo holgada para Helvetica: evita que los títulos alineados
    // a la derecha se recorten en el borde de la página.
    let factor = if bold { 0.60 } else { 0.54 };
    pdf_safe(s).chars().count() as f32 * size_pt * factor * 0.3528
}

fn wrap_lines(text: &str, width_mm: f32, size_pt: f32, bold: bool) -> Vec<String> {
    let factor = if bold { 0.55 } else { 0.50 };
    let max_chars = ((width_mm / (size_pt * factor * 0.3528)).floor() as usize).max(4);
    let mut lines = Vec::new();
    for raw_line in text.replace('\r', "").split('\n') {
        let words: Vec<&str> = raw_line.split_whitespace().collect();
        if words.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in words {
            let mut w = word.to_string();
            // Divide palabras más largas que el ancho disponible.
            while w.chars().count() > max_chars {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let head: String = w.chars().take(max_chars).collect();
                let tail: String = w.chars().skip(max_chars).collect();
                lines.push(head);
                w = tail;
            }
            if current.is_empty() {
                current = w;
            } else if current.chars().count() + 1 + w.chars().count() <= max_chars {
                current.push(' ');
                current.push_str(&w);
            } else {
                lines.push(std::mem::take(&mut current));
                current = w;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn rgb(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or(0x333333);
    let r = ((v >> 16) & 0xFF) as f32 / 255.0;
    let g = ((v >> 8) & 0xFF) as f32 / 255.0;
    let b = (v & 0xFF) as f32 / 255.0;
    Color::Rgb(Rgb::new(r, g, b, None))
}

const C_DARK: &str = "#1f2a37";
const C_MUTED: &str = "#5b6776";
const C_GREEN: &str = "#0e6b57";
const C_GREEN_SOFT: &str = "#e6f3ee";
const C_LINE: &str = "#cbd5df";
const C_ROW_ALT: &str = "#f6f8fa";
const C_AMBER: &str = "#b45309";
const C_RED: &str = "#b42318";

struct Pdf {
    pages: Vec<Vec<Op>>,
    page: usize,
    w: f32,
    h: f32,
    y: f32,
    top_margin: f32,
    bottom_margin: f32,
}

impl Pdf {
    fn new(_title: &str, landscape: bool) -> Self {
        let (w, h) = if landscape { (279.4_f32, 215.9_f32) } else { (215.9_f32, 279.4_f32) };
        Pdf {
            pages: vec![Vec::new()],
            page: 0,
            w,
            h,
            y: 18.0,
            top_margin: 18.0,
            bottom_margin: 16.0,
        }
    }

    fn add_page(&mut self) {
        self.pages.push(Vec::new());
        self.page = self.pages.len() - 1;
        self.y = self.top_margin;
    }

    fn ensure(&mut self, needed_mm: f32) {
        if self.y + needed_mm > self.h - self.bottom_margin {
            self.add_page();
            self.y = self.top_margin;
        }
    }

    fn text(&mut self, x: f32, baseline_top: f32, size: f32, s: &str, bold: bool) {
        self.text_colored(x, baseline_top, size, s, bold, C_DARK);
    }

    fn text_colored(&mut self, x: f32, baseline_top: f32, size: f32, s: &str, bold: bool, color: &str) {
        let clean = pdf_safe(s);
        if clean.is_empty() {
            return;
        }
        let y = self.h - baseline_top;
        let font = if bold { BuiltinFont::HelveticaBold } else { BuiltinFont::Helvetica };
        let ops = &mut self.pages[self.page];
        ops.push(Op::StartTextSection);
        ops.push(Op::SetTextCursor { pos: Point::new(Mm(x), Mm(y)) });
        ops.push(Op::SetFont { font: PdfFontHandle::Builtin(font), size: Pt(size) });
        ops.push(Op::SetFillColor { col: rgb(color) });
        ops.push(Op::ShowText { items: vec![TextItem::Text(clean)] });
        ops.push(Op::EndTextSection);
    }

    fn text_center(&mut self, x: f32, width: f32, baseline_top: f32, size: f32, s: &str, bold: bool, color: &str) {
        let tw = text_width_mm(s, size, bold);
        self.text_colored(x + ((width - tw) / 2.0).max(0.5), baseline_top, size, s, bold, color);
    }

    fn text_right(&mut self, x_right: f32, baseline_top: f32, size: f32, s: &str, bold: bool, color: &str) {
        let tw = text_width_mm(s, size, bold);
        self.text_colored(x_right - tw, baseline_top, size, s, bold, color);
    }

    fn rect_fill(&mut self, x: f32, y_top: f32, w: f32, h: f32, color: &str) {
        let y = self.h - y_top - h;
        let ops = &mut self.pages[self.page];
        ops.push(Op::SetFillColor { col: rgb(color) });
        ops.push(Op::DrawRectangle {
            rectangle: Rect {
                x: Pt::from(Mm(x)),
                y: Pt::from(Mm(y)),
                width: Pt::from(Mm(w)),
                height: Pt::from(Mm(h)),
                mode: Some(PaintMode::Fill),
                winding_order: None,
            },
        });
    }

    fn line(&mut self, x1: f32, y1_top: f32, x2: f32, y2_top: f32, thickness: f32, color: &str) {
        let y1 = self.h - y1_top;
        let y2 = self.h - y2_top;
        let ops = &mut self.pages[self.page];
        ops.push(Op::SetOutlineColor { col: rgb(color) });
        ops.push(Op::SetOutlineThickness { pt: Pt(thickness) });
        ops.push(Op::DrawLine {
            line: Line {
                points: vec![
                    LinePoint { p: Point::new(Mm(x1), Mm(y1)), bezier: false },
                    LinePoint { p: Point::new(Mm(x2), Mm(y2)), bezier: false },
                ],
                is_closed: false,
            },
        });
    }

    fn stroke_box(&mut self, x: f32, y_top: f32, w: f32, h: f32, thickness: f32, color: &str) {
        self.line(x, y_top, x + w, y_top, thickness, color);
        self.line(x + w, y_top, x + w, y_top + h, thickness, color);
        self.line(x + w, y_top + h, x, y_top + h, thickness, color);
        self.line(x, y_top + h, x, y_top, thickness, color);
    }

    /// Dibuja texto envuelto. `y_top` es la parte superior del bloque. Devuelve la nueva `y`.
    fn wrapped(&mut self, x: f32, mut y_top: f32, width: f32, size: f32, text: &str, bold: bool, color: &str) -> f32 {
        let line_h = size * 0.3528 * 1.38;
        let lines = wrap_lines(text, width, size, bold);
        for line in lines {
            if y_top + line_h > self.h - self.bottom_margin {
                self.add_page();
                y_top = self.y;
            }
            let baseline = y_top + size * 0.3528 * 0.82;
            self.text_colored(x, baseline, size, &line, bold, color);
            y_top += line_h;
        }
        y_top
    }

    fn header(&mut self, school: &SchoolConfig, title: &str, subtitle: &str) {
        let tipo_txt = if school.tipo_plantel == "cam" {
            crate::catalog::tipo_plantel_nombre("cam", school.cam_tipo.as_deref())
        } else {
            nivel_nombre(&school.tipo_plantel).to_string()
        };
        self.text(12.0, 17.0, 11.5, &school.nombre, true);
        self.text_colored(
            12.0,
            22.5,
            7.5,
            &format!(
                "CCT {} · Turno {} · {} · Ciclo escolar {}",
                school.cct,
                school.turno,
                tipo_txt,
                school.ciclo_escolar
            ),
            false,
            C_MUTED,
        );
        self.text_right(self.w - 12.0, 17.0, 12.0, title, true, C_GREEN);
        self.text_right(self.w - 12.0, 22.5, 7.5, subtitle, false, C_MUTED);
        self.line(12.0, 26.5, self.w - 12.0, 26.5, 1.1, C_GREEN);
        self.y = 31.5;
    }

    fn signatures(&mut self) {
        self.ensure(28.0);
        let y = (self.y + 8.0).max(self.h - 34.0);
        self.line(18.0, y, 92.0, y, 0.5, C_DARK);
        self.line(self.w - 92.0, y, self.w - 18.0, y, 0.5, C_DARK);
        self.text_center(18.0, 74.0, y + 4.5, 7.5, "Docente responsable", false, C_MUTED);
        self.text_center(self.w - 92.0, 74.0, y + 4.5, 7.5, "Padre, madre o tutor", false, C_MUTED);
        self.y = y + 9.0;
    }

    fn finish(mut self, footer: &str) -> AppResult<Vec<u8>> {
        let total = self.pages.len();
        for i in 0..total {
            self.page = i;
            let y = self.h - 7.0;
            self.line(12.0, y - 3.5, self.w - 12.0, y - 3.5, 0.3, C_LINE);
            self.text_colored(12.0, y, 6.8, footer, false, C_MUTED);
            self.text_right(self.w - 12.0, y, 6.8, &format!("Página {} de {}", i + 1, total), false, C_MUTED);
        }
        let w = self.w;
        let h = self.h;
        let mut doc = PdfDocument::new("AulaMX");
        let pages: Vec<PdfPage> = self
            .pages
            .into_iter()
            .map(|ops| PdfPage::new(Mm(w), Mm(h), ops))
            .collect();
        doc.with_pages(pages);
        let mut warnings = Vec::new();
        let bytes = doc.save(&PdfSaveOptions::default(), &mut warnings);
        Ok(bytes)
    }
}

fn load_all_grades(conn: &Connection, classroom_id: i64) -> AppResult<GradeMap> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT student_id, item_id, periodo, calificacion, nivel, observacion FROM grades WHERE classroom_id = ?1",
    )?;
    let rows = stmt.query_map(params![classroom_id], |r| {
        Ok((
            (r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?),
            (r.get::<_, Option<i64>>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?),
        ))
    })?;
    for row in rows {
        let (k, v) = row?;
        map.insert(k, v);
    }
    Ok(map)
}

fn final_numeric_item(grades: &GradeMap, student_id: i64, item_id: i64) -> Option<f64> {
    let mut vals = Vec::new();
    for p in 1..=3 {
        let v = grades.get(&(student_id, item_id, p)).and_then(|g| g.0)?;
        vals.push(v);
    }
    Some(round1(vals.iter().sum::<i64>() as f64 / 3.0))
}

fn status_for(
    school: &SchoolConfig,
    classroom: &Classroom,
    items: &[Item],
    grades: &GradeMap,
    student_id: i64,
) -> (Option<f64>, String) {
    let es_cual = classroom.eval_mode == "cualitativa";
    if es_cual {
        let msg = match school.tipo_plantel.as_str() {
            "cam" => "Evaluación cualitativa con PCA. Acreditación por cursar el grado; sin retención.".to_string(),
            _ => "Acreditación por cursar el grado. Promoción al grado siguiente.".to_string(),
        };
        return (None, msg);
    }
    if classroom.nivel == "primaria" && classroom.grado == 1 {
        return (None, "Acreditación por cursar el grado. Promoción procedente.".into());
    }
    if classroom.eval_mode == "numerico_campos" || classroom.nivel == "primaria" {
        // Primaria: promedio por campo formativo (si es por asignaturas, se promedian las disciplinas del campo).
        let mut field_avgs: Vec<(String, f64)> = Vec::new();
        for campo in ["lenguajes", "saberes", "etica", "humano"] {
            let field_items: Vec<&Item> = items.iter().filter(|i| i.campo == campo && i.acreditable).collect();
            if field_items.is_empty() {
                continue;
            }
            let mut vals = Vec::new();
            let mut complete = true;
            for it in &field_items {
                if let Some(f) = final_numeric_item(grades, student_id, it.id) {
                    vals.push(f);
                } else {
                    complete = false;
                }
            }
            if complete && !vals.is_empty() {
                field_avgs.push((campo.to_string(), round1(vals.iter().sum::<f64>() / vals.len() as f64)));
            }
        }
        if field_avgs.len() < 4 {
            return (None, "Captura incompleta: faltan periodos por registrar.".into());
        }
        let failed: Vec<String> = field_avgs
            .iter()
            .filter(|(_, v)| *v < 6.0)
            .map(|(c, _)| campo_nombre(c))
            .collect();
        let general = round1(field_avgs.iter().map(|(_, v)| *v).sum::<f64>() / field_avgs.len() as f64);
        if failed.is_empty() {
            (Some(general), "Acreditado. Promoción procedente.".into())
        } else {
            (Some(general), format!("No acreditado en: {}. Requiere apoyo.", failed.join(", ")))
        }
    } else {
        // Secundaria
        let acreditables: Vec<&Item> = items.iter().filter(|i| i.acreditable).collect();
        let mut vals = Vec::new();
        let mut failed = Vec::new();
        let mut complete = true;
        for it in &acreditables {
            if let Some(f) = final_numeric_item(grades, student_id, it.id) {
                vals.push(f);
                if f < 6.0 {
                    failed.push(it.nombre.as_str());
                }
            } else {
                complete = false;
            }
        }
        if !complete || vals.is_empty() {
            return (None, "Captura incompleta: faltan periodos por registrar.".into());
        }
        let general = round1(vals.iter().sum::<f64>() / vals.len() as f64);
        let msg = if failed.is_empty() {
            "Acreditado. Promoción procedente.".to_string()
        } else if failed.len() <= 4 {
            format!(
                "Regularización: {} disciplina(s) no acreditada(s): {}.",
                failed.len(),
                failed.join(", ")
            )
        } else {
            format!("No acreditado: {} disciplinas no acreditadas. Repite grado.", failed.len())
        };
        (Some(general), msg)
    }
}

struct BoletaCtx<'a> {
    school: &'a SchoolConfig,
    classroom: &'a Classroom,
    items: &'a [Item],
    periods: &'a [Period],
    grades: &'a GradeMap,
    att: &'a HashMap<i64, AttCounts>,
    periodo_actual: i64,
}

fn boleta_title(ctx: &BoletaCtx) -> (&'static str, String) {
    let c = ctx.classroom;
    if ctx.school.tipo_plantel == "cam" {
        return ("INFORME DE EVALUACIÓN · CAM", "Evaluación formativa por campos y talleres · PCA individual".into());
    }
    let grado = if c.nivel == "inicial" || c.nivel == "formacion_trabajo" {
        nivel_nombre(&c.nivel).to_string()
    } else {
        format!("{}° de {}", c.grado, nivel_nombre(&c.nivel).to_lowercase())
    };
    ("BOLETA DE EVALUACIÓN", format!("{} · Grupo {} · Ciclo {}", grado, c.nombre, ctx.school.ciclo_escolar))
}

fn draw_boleta(pdf: &mut Pdf, ctx: &BoletaCtx, sg: &StudentGrades, first_on_page: bool) {
    let c = ctx.classroom;
    let st = &sg.student;
    let es_cual = c.eval_mode == "cualitativa";
    let (title, subtitle) = boleta_title(ctx);
    if !first_on_page {
        pdf.add_page();
    }
    pdf.header(ctx.school, title, &subtitle);

    // Datos del alumno.
    let y0 = pdf.y;
    let w = pdf.w - 24.0;
    pdf.rect_fill(12.0, y0, w, 13.5, C_GREEN_SOFT);
    pdf.text(15.0, y0 + 5.0, 7.0, "ALUMNO(A)", true);
    pdf.text(48.0, y0 + 5.0, 9.0, &st.nombre_completo, true);
    let curp = st.curp.clone().unwrap_or_else(|| "No registada".into());
    pdf.text(15.0, y0 + 10.3, 7.0, &format!("CURP: {curp}"), false);
    let grado_txt = if c.grado > 0 { format!("{}°", c.grado) } else { "—".into() };
    pdf.text(95.0, y0 + 10.3, 7.0, &format!("Nivel: {} · Grado: {grado_txt} · Grupo: {}", nivel_nombre(&c.nivel), c.nombre), false);
    let pname = ctx.periods.iter().find(|p| p.numero == ctx.periodo_actual).map(|p| p.nombre.clone()).unwrap_or_default();
    pdf.text_right(pdf.w - 15.0, y0 + 5.0, 7.2, &format!("Entrega: {pname}"), false, C_MUTED);
    pdf.y = y0 + 17.0;

    // ---------------- Tabla de resultados ----------------
    let x0 = 12.0;
    let name_w = 86.0;
    let per_w = 31.0;
    let fin_w = 25.0;
    let table_w = name_w + per_w * 3.0 + fin_w;
    let panel_x = x0 + table_w + 5.0;
    let panel_w = pdf.w - 12.0 - panel_x;
    let header_h = 7.0;
    let row_h = 5.6;
    let group_h = 5.4;
    let mut y = pdf.y;

    // Encabezado de tabla.
    pdf.rect_fill(x0, y, table_w, header_h, C_GREEN);
    pdf.text_colored(x0 + 2.0, y + 4.7, 7.3, if es_cual { "Campo formativo / taller" } else { "Campo formativo / disciplina" }, true, "#ffffff");
    pdf.text_center(x0 + name_w, per_w, y + 4.7, 7.3, "Periodo 1", true, "#ffffff");
    pdf.text_center(x0 + name_w + per_w, per_w, y + 4.7, 7.3, "Periodo 2", true, "#ffffff");
    pdf.text_center(x0 + name_w + 2.0 * per_w, per_w, y + 4.7, 7.3, "Periodo 3", true, "#ffffff");
    pdf.text_center(x0 + name_w + 3.0 * per_w, fin_w, y + 4.7, 7.3, if es_cual { "Logro" } else { "Final" }, true, "#ffffff");
    y += header_h;

    let mut num_rows = 0usize;
    if !es_cual && c.eval_mode == "numerico_asignaturas" {
        for campo in ["lenguajes", "saberes", "etica", "humano", "taller"] {
            let group: Vec<&Item> = ctx.items.iter().filter(|i| i.campo == campo).collect();
            if group.is_empty() {
                continue;
            }
            num_rows += 1;
            // Fila de campo con promedio final del campo.
            pdf.rect_fill(x0, y, table_w, group_h, C_GREEN_SOFT);
            pdf.text(x0 + 2.0, y + 3.9, 7.2, &campo_nombre(campo), true);
            let mut field_vals = Vec::new();
            let mut field_complete = true;
            let acreditables: Vec<&&Item> = group.iter().filter(|i| i.acreditable).collect();
            for it in &acreditables {
                if let Some(f) = final_numeric_item(ctx.grades, st.id, it.id) {
                    field_vals.push(f);
                } else {
                    field_complete = false;
                }
            }
            let field_avg = if field_complete && !field_vals.is_empty() {
                Some(round1(field_vals.iter().sum::<f64>() / field_vals.len() as f64))
            } else {
                None
            };
            pdf.text_center(x0 + name_w + 3.0 * per_w, fin_w, y + 3.9, 7.2, field_avg.map(|v| format!("{v:.1}")).as_deref().unwrap_or("—"), true, C_GREEN);
            y += group_h;
            for (ri, it) in group.iter().enumerate() {
                if ri % 2 == 1 {
                    pdf.rect_fill(x0, y, table_w, row_h, C_ROW_ALT);
                }
                pdf.text(x0 + 4.0, y + 4.0, 7.3, &it.nombre, false);
                for p in 1..=3i64 {
                    let v = ctx.grades.get(&(st.id, it.id, p)).and_then(|g| g.0);
                    let s = v.map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                    pdf.text_center(x0 + name_w + (p as f32 - 1.0) * per_w, per_w, y + 4.0, 8.2, &s, v.is_some(), C_DARK);
                }
                let f = final_numeric_item(ctx.grades, st.id, it.id);
                pdf.text_center(x0 + name_w + 3.0 * per_w, fin_w, y + 4.0, 8.2, f.map(|v| format!("{v:.1}")).as_deref().unwrap_or("—"), true, C_DARK);
                y += row_h;
                num_rows += 1;
            }
        }
    } else {
        for (ri, it) in ctx.items.iter().enumerate() {
            if ri % 2 == 1 {
                pdf.rect_fill(x0, y, table_w, row_h, C_ROW_ALT);
            }
            pdf.text(x0 + 2.0, y + 4.0, 7.4, &it.nombre, false);
            let mut logro_pts: Vec<i64> = Vec::new();
            for p in 1..=3i64 {
                let g = ctx.grades.get(&(st.id, it.id, p));
                let s = if es_cual {
                    g.and_then(|x| x.1.as_deref()).map(nivel_logro_nombre).unwrap_or("—").to_string()
                } else {
                    g.and_then(|x| x.0).map(|n| n.to_string()).unwrap_or_else(|| "—".into())
                };
                if es_cual {
                    if let Some(n) = g.and_then(|x| x.1.as_deref()) {
                        if let Some((k, _)) = NIVELES_LOGRO.iter().find(|(k, _)| *k == n) {
                            logro_pts.push(match *k {
                                "requiere_apoyo" => 1,
                                "en_proceso" => 2,
                                "logrado" => 3,
                                _ => 4,
                            });
                        }
                    }
                }
                pdf.text_center(x0 + name_w + (p as f32 - 1.0) * per_w, per_w, y + 4.0, 7.4, &s, s != "—", C_DARK);
            }
            if es_cual {
                let txt = if logro_pts.len() == 3 {
                    let avg = logro_pts.iter().sum::<i64>() as f64 / 3.0;
                    match avg.round() as i64 {
                        1 => "Requiere apoyo",
                        2 => "En proceso",
                        3 => "Logrado",
                        _ => "Destacado",
                    }
                } else {
                    "—"
                };
                pdf.text_center(x0 + name_w + 3.0 * per_w, fin_w, y + 4.0, 7.1, txt, txt != "—", C_DARK);
            } else {
                let f = final_numeric_item(ctx.grades, st.id, it.id);
                pdf.text_center(x0 + name_w + 3.0 * per_w, fin_w, y + 4.0, 7.8, f.map(|v| format!("{v:.1}")).as_deref().unwrap_or("—"), true, C_DARK);
            }
            y += row_h;
            num_rows += 1;
        }
    }
    let _ = num_rows;
    // Líneas verticales y borde inferior.
    let table_bottom = y;
    for k in 0..=4 {
        let lx = x0 + name_w + k as f32 * per_w;
        let lx = if k == 4 { lx } else { lx.min(x0 + table_w - fin_w) };
        if k < 4 {
            pdf.line(lx, pdf.y, lx, table_bottom, 0.25, C_LINE);
        }
    }
    pdf.line(x0 + name_w + 3.0 * per_w, pdf.y, x0 + name_w + 3.0 * per_w, table_bottom, 0.25, C_LINE);
    pdf.stroke_box(x0, pdf.y, table_w, table_bottom - pdf.y, 0.4, C_LINE);

    // Panel derecho: promedio, asistencia y situación.
    let (promedio, situacion) = status_for(ctx.school, c, ctx.items, ctx.grades, st.id);
    let att = ctx.att.get(&st.id).copied().unwrap_or_default();
    let mut py = pdf.y;
    pdf.rect_fill(panel_x, py, panel_w, 19.0, "#f3f6f9");
    pdf.text(panel_x + 2.5, py + 4.5, 6.7, "PROMEDIO FINAL", true);
    pdf.text(panel_x + 2.5, py + 11.8, 15.0, &promedio.map(|p| format!("{p:.1}")).unwrap_or_else(|| "—".into()), true);
    pdf.text_colored(panel_x + 2.5, py + 16.6, 6.1, if es_cual { "Escala cualitativa" } else { "Escala oficial 5–10 / 6–10" }, false, C_MUTED);
    py += 21.5;

    pdf.rect_fill(panel_x, py, panel_w, 24.0, "#f3f6f9");
    pdf.text(panel_x + 2.5, py + 4.5, 6.7, "ASISTENCIA", true);
    let total = att.total();
    if total > 0 {
        pdf.text(panel_x + 2.5, py + 11.8, 13.5, &format!("{:.0}%", att.pct().unwrap_or(0.0)), true);
        let line1 = format!("{} de {} días", att.asistidos(), total);
        let line2 = format!("Faltas {} · Retardos {} · Just. {}", att.ausentes, att.retardos, att.justificados);
        pdf.text_colored(panel_x + 2.5, py + 17.0, 6.3, &line1, false, C_MUTED);
        pdf.text_colored(panel_x + 2.5, py + 21.2, 6.3, &line2, false, C_MUTED);
    } else {
        pdf.text_colored(panel_x + 2.5, py + 12.0, 7.0, "Sin registros", false, C_MUTED);
    }
    py += 26.5;

    pdf.rect_fill(panel_x, py, panel_w, 16.0, "#fff7e8");
    pdf.text(panel_x + 2.5, py + 4.5, 6.7, "SITUACIÓN", true);
    let mut sy = py + 7.9;
    for line in wrap_lines(&situacion, panel_w - 5.0, 6.3, false).into_iter().take(3) {
        pdf.text_colored(panel_x + 2.5, sy, 6.3, &line, false, C_AMBER);
        sy += 2.9;
    }

    pdf.y = table_bottom.max(py + 16.0) + 4.0;

    // ---------------- Observaciones ----------------
    pdf.ensure(12.0);
    pdf.text_colored(12.0, pdf.y + 4.0, 9.0, "Observaciones y sugerencias sobre los aprendizajes", true, C_GREEN);
    pdf.y += 7.0;

    let mut obs_count = 0usize;
    for it in ctx.items {
        for p in 1..=3i64 {
            let obs = ctx
                .grades
                .get(&(st.id, it.id, p))
                .map(|g| g.2.trim().to_string())
                .unwrap_or_default();
            if obs.is_empty() {
                continue;
            }
            obs_count += 1;
            let label = format!("{} · {}", it.nombre, ctx.periods.iter().find(|x| x.numero == p).map(|x| x.nombre.as_str()).unwrap_or("Periodo"));
            let lines = wrap_lines(&obs, pdf.w - 34.0, 7.8, false);
            let needed = 4.2 + lines.len() as f32 * 3.8 + 1.5;
            pdf.ensure(needed);
            pdf.text_colored(12.0, pdf.y + 3.2, 7.4, &label, true, C_DARK);
            pdf.y += 4.2;
            pdf.y = pdf.wrapped(14.0, pdf.y, pdf.w - 33.0, 7.8, &obs, false, C_DARK) + 1.2;
        }
    }
    if obs_count == 0 {
        pdf.text_colored(12.0, pdf.y + 3.5, 7.8, "Sin observaciones registradas para este alumno.", false, C_MUTED);
        pdf.y += 6.0;
    }

    // ---------------- PCA para CAM ----------------
    if ctx.school.tipo_plantel == "cam" {
        pdf.ensure(14.0);
        pdf.text_colored(12.0, pdf.y + 4.0, 9.0, "Propuesta Curricular Adaptada (PCA)", true, C_GREEN);
        pdf.y += 7.0;
        if let Some(pca) = &st.pca {
            let fields = [
                ("Diagnóstico / barreras", pca.diagnostico.trim()),
                ("Apoyos", pca.apoyos.trim()),
                ("Ajustes razonables", pca.ajustes.trim()),
                ("Metas y aprendizajes esperados", pca.metas.trim()),
            ];
            let mut any = false;
            for (label, value) in fields {
                if value.is_empty() {
                    continue;
                }
                any = true;
                pdf.ensure(10.0);
                pdf.text(12.0, pdf.y + 3.2, 7.6, label, true);
                pdf.y += 4.3;
                pdf.y = pdf.wrapped(14.0, pdf.y, pdf.w - 33.0, 7.8, value, false, C_DARK) + 1.2;
            }
            if !any {
                pdf.text_colored(12.0, pdf.y + 3.5, 7.8, "PCA sin capturar. El docente debe registrarla en el perfil del alumno.", false, C_MUTED);
                pdf.y += 6.0;
            }
        } else {
            pdf.text_colored(12.0, pdf.y + 3.5, 7.8, "PCA sin capturar. El docente debe registrarla en el perfil del alumno.", false, C_MUTED);
            pdf.y += 6.0;
        }
    }

    pdf.y += 2.0;
    pdf.signatures();
    let lugar = if ctx.school.municipio.trim().is_empty() { String::new() } else { format!("{}, ", ctx.school.municipio) };
    pdf.text_colored(12.0, pdf.h - 26.0, 7.0, &format!("{lugar}{}", Local::now().format("%d/%m/%Y")), false, C_MUTED);
}

pub fn boletas_pdf(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<ReportFile> {
    let periodo = req.periodo.unwrap_or(1);
    let resp = get_grades(conn, actor, req.classroom_id, periodo)?;
    let school = get_school(conn)?;
    let att = attendance_counts(conn, req.classroom_id, None, None)?;
    let grades = load_all_grades(conn, req.classroom_id)?;
    let selected: Vec<StudentGrades> = match &req.student_ids {
        Some(ids) if !ids.is_empty() => {
            if ids.len() > 1000 {
                return Err(AppError::BadRequest("Demasiados alumnos seleccionados para un solo reporte.".into()));
            }
            let mut out = Vec::new();
            for id in ids {
                let found = resp.estudiantes.iter().find(|s| s.student.id == *id).ok_or_else(|| {
                    AppError::BadRequest("Uno de los alumnos seleccionados no está activo en el grupo.".into())
                })?;
                out.push(found.clone());
            }
            out
        }
        _ => resp.estudiantes.clone(),
    };
    if selected.is_empty() {
        return Err(AppError::BadRequest("El grupo no tiene alumnos activos para generar boletas.".into()));
    }
    let ctx = BoletaCtx {
        school: &school,
        classroom: &resp.classroom,
        items: &resp.items,
        periods: &resp.periodos,
        grades: &grades,
        att: &att,
        periodo_actual: periodo,
    };
    let mut pdf = Pdf::new("Boletas de evaluación", true);
    for (i, sg) in selected.iter().enumerate() {
        draw_boleta(&mut pdf, &ctx, sg, i == 0);
    }
    let footer = format!(
        "AulaMX · Documento de apoyo al control escolar · {} · Generado el {}",
        school.nombre,
        Local::now().format("%d/%m/%Y %H:%M")
    );
    let bytes = pdf.finish(&footer)?;
    let filename = format!(
        "boletas_{}_P{}_{}.pdf",
        slug(&resp.classroom.nombre),
        periodo,
        Local::now().format("%Y%m%d")
    );
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "reporte_boletas",
        Some("grupo"),
        Some(&resp.classroom.id.to_string()),
        &format!("periodo={periodo}; alumnos={}; archivo={filename}", selected.len()),
    )?;
    Ok(ReportFile {
        filename,
        content_type: CONTENT_TYPE_PDF.into(),
        bytes,
    })
}

// ---------------------------------------------------------------------------
// XLSX de calificaciones
// ---------------------------------------------------------------------------

fn xf_header() -> Format {
    Format::new()
        .set_bold()
        .set_font_color(XColor::White)
        .set_background_color(XColor::RGB(0x0E6B57))
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center)
        .set_text_wrap()
}

fn xf_text() -> Format {
    Format::new().set_border(FormatBorder::Thin)
}

fn xf_center() -> Format {
    Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center)
}

pub fn grades_xlsx(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<ReportFile> {
    if actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría no tiene acceso a calificaciones.".into()));
    }
    let periodo = req.periodo.unwrap_or(1);
    let resp = get_grades(conn, actor, req.classroom_id, periodo)?;
    let school = get_school(conn)?;
    let period_name = resp
        .periodos
        .iter()
        .find(|p| p.numero == periodo)
        .map(|p| p.nombre.clone())
        .unwrap_or_else(|| format!("Periodo {periodo}"));
    let c = &resp.classroom;

    let mut wb = Workbook::new();
    {
        let ws = wb.add_worksheet();
        ws.set_name("Calificaciones").map_err(|e| AppError::Internal(e.to_string()))?;
        let last_col = (4 + resp.items.len() + 1) as u16;
        ws.merge_range(0, 0, 0, last_col, &format!("{} · {} · {}", school.nombre, c.nombre, period_name), &xf_header())
            .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.set_row_height(0, 26).ok();
        ws.merge_range(
            1,
            0,
            1,
            last_col,
            &format!(
                "CCT {} · Ciclo {} · Evaluación {} · {}",
                school.cct,
                school.ciclo_escolar,
                if resp.es_cualitativo { "cualitativa" } else { "numérica" },
                school.modalidad
            ),
            &Format::new().set_italic().set_font_color(XColor::RGB(0x5B6776)),
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;

        let hrow = 3u32;
        let headers = ["#", "Apellidos", "Nombres", "CURP"];
        for (i, h) in headers.iter().enumerate() {
            ws.write_string_with_format(hrow, i as u16, *h, &xf_header())
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        for (j, it) in resp.items.iter().enumerate() {
            ws.write_string_with_format(hrow, (4 + j) as u16, &it.nombre, &xf_header())
                .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        let prom_col = (4 + resp.items.len()) as u16;
        ws.write_string_with_format(hrow, prom_col, if resp.es_cualitativo { "% Logro" } else { "Promedio" }, &xf_header())
            .map_err(|e| AppError::Internal(e.to_string()))?;
        for (j, _it) in resp.items.iter().enumerate() {
            ws.set_column_width((4 + j) as u16, 11).ok();
        }
        ws.set_column_width(0, 5).ok();
        ws.set_column_width(1, 24).ok();
        ws.set_column_width(2, 24).ok();
        ws.set_column_width(3, 22).ok();
        ws.set_column_width(prom_col, 11).ok();
        ws.set_freeze_panes(4, 4).ok();

        for (ri, sg) in resp.estudiantes.iter().enumerate() {
            let row = (hrow + 1 + ri as u32) as u32;
            let st = &sg.student;
            ws.write_number_with_format(row, 0, (ri + 1) as f64, &xf_center()).ok();
            ws.write_string_with_format(row, 1, &st.apellidos, &xf_text()).ok();
            ws.write_string_with_format(row, 2, &st.nombres, &xf_text()).ok();
            ws.write_string_with_format(row, 3, st.curp.as_deref().unwrap_or(""), &xf_text()).ok();
            let mut nums = Vec::new();
            let mut levels = Vec::new();
            for (j, cell) in sg.celdas.iter().enumerate() {
                let col = (4 + j) as u16;
                if resp.es_cualitativo {
                    let s = cell.nivel.as_deref().map(nivel_logro_nombre).unwrap_or("");
                    ws.write_string_with_format(row, col, s, &xf_center()).ok();
                    if let Some(n) = cell.nivel.as_deref() {
                        levels.push(if matches!(n, "logrado" | "destacado") { 1.0 } else { 0.0 });
                    }
                } else if let Some(cal) = cell.calificacion {
                    ws.write_number_with_format(row, col, cal as f64, &xf_center()).ok();
                    if resp.items.get(j).map(|i| i.acreditable).unwrap_or(true) {
                        nums.push(cal as f64);
                    }
                } else {
                    ws.write_string_with_format(row, col, "", &xf_center()).ok();
                }
            }
            if resp.es_cualitativo {
                if !levels.is_empty() {
                    let pct = round1(levels.iter().sum::<f64>() * 100.0 / levels.len() as f64);
                    ws.write_string_with_format(row, prom_col, &format!("{pct:.0}%"), &xf_center()).ok();
                } else {
                    ws.write_string_with_format(row, prom_col, "", &xf_center()).ok();
                }
            } else if !nums.is_empty() {
                let avg = round1(nums.iter().sum::<f64>() / nums.len() as f64);
                ws.write_number_with_format(row, prom_col, avg, &Format::new().set_bold().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_num_format("0.0")).ok();
            } else {
                ws.write_string_with_format(row, prom_col, "", &xf_center()).ok();
            }
        }
        let last_row = hrow + resp.estudiantes.len() as u32;
        ws.autofilter(hrow, 0, last_row, prom_col).ok();
        let legend_row = last_row + 2;
        let legend = if resp.es_cualitativo {
            "Niveles: RA = Requiere apoyo · EP = En proceso · L = Logrado · D = Destacado. % Logro = porcentaje de rubros en Logrado o Destacado."
        } else {
            "Promedio calculado solo con rubros acreditables capturados. La Educación Socioemocional/Tutoría no se considera para acreditación en secundaria."
        };
        ws.merge_range(legend_row, 0, legend_row, last_col, legend, &Format::new().set_italic().set_font_color(XColor::RGB(0x5B6776)))
            .map_err(|e| AppError::Internal(e.to_string()))?;
    }

    // Hoja de observaciones
    {
        let ws = wb.add_worksheet();
        ws.set_name("Observaciones").map_err(|e| AppError::Internal(e.to_string()))?;
        let headers = ["Alumno(a)", "Rubro", "Nivel / Calificación", "Observación"];
        for (i, h) in headers.iter().enumerate() {
            ws.write_string_with_format(0, i as u16, *h, &xf_header()).map_err(|e| AppError::Internal(e.to_string()))?;
        }
        ws.set_column_width(0, 32).ok();
        ws.set_column_width(1, 30).ok();
        ws.set_column_width(2, 18).ok();
        ws.set_column_width(3, 90).ok();
        ws.set_freeze_panes(1, 0).ok();
        let mut row = 1u32;
        for sg in &resp.estudiantes {
            for (j, cell) in sg.celdas.iter().enumerate() {
                let val = if resp.es_cualitativo {
                    cell.nivel.as_deref().map(nivel_logro_nombre).unwrap_or("").to_string()
                } else {
                    cell.calificacion.map(|c| c.to_string()).unwrap_or_default()
                };
                if cell.observacion.trim().is_empty() && val.is_empty() {
                    continue;
                }
                let item = resp.items.get(j).map(|i| i.nombre.as_str()).unwrap_or("");
                ws.write_string(row, 0, &sg.student.nombre_completo).ok();
                ws.write_string(row, 1, item).ok();
                ws.write_string(row, 2, &val).ok();
                ws.write_string(row, 3, cell.observacion.trim()).ok();
                row += 1;
            }
        }
    }

    let bytes = wb.save_to_buffer().map_err(|e| AppError::Internal(format!("XLSX: {e}")))?;
    let filename = format!(
        "calificaciones_{}_P{}_{}.xlsx",
        slug(&c.nombre),
        periodo,
        Local::now().format("%Y%m%d")
    );
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "reporte_calificaciones_xlsx",
        Some("grupo"),
        Some(&c.id.to_string()),
        &format!("periodo={periodo}; alumnos={}; archivo={filename}", resp.estudiantes.len()),
    )?;
    Ok(ReportFile {
        filename,
        content_type: CONTENT_TYPE_XLSX.into(),
        bytes,
    })
}

// ---------------------------------------------------------------------------
// Asistencia
// ---------------------------------------------------------------------------

struct AttendanceReportData {
    classroom: Classroom,
    students: Vec<(i64, String, String)>,
    dates: Vec<String>,
    records: HashMap<(i64, String), String>,
    sessions: Vec<(String, String, String)>,
    counts: HashMap<i64, AttCounts>,
}

fn attendance_report_data(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<AttendanceReportData> {
    let classroom = get_classroom(conn, req.classroom_id)?;
    require_view_classroom(actor, &classroom)?;
    let hasta = req.hasta.clone().unwrap_or_else(today_local);
    let desde = req
        .desde
        .clone()
        .unwrap_or_else(|| (Local::now().date_naive() - Duration::days(29)).format("%Y-%m-%d").to_string());
    validate_date(&desde)?;
    validate_date(&hasta)?;
    if desde > hasta {
        return Err(AppError::BadRequest("El rango de fechas está invertido.".into()));
    }
    let students = crate::attendance::active_students_basic(conn, req.classroom_id)?;
    let mut sessions = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT fecha, estado, metodo FROM attendance_sessions WHERE classroom_id = ?1 AND fecha BETWEEN ?2 AND ?3 ORDER BY fecha",
        )?;
        let rows = stmt.query_map(params![req.classroom_id, desde, hasta], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in rows {
            sessions.push(row?);
        }
    }
    let dates: Vec<String> = sessions.iter().map(|s| s.0.clone()).collect();
    let mut records = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT r.student_id, s.fecha, r.estado FROM attendance_records r
             JOIN attendance_sessions s ON s.id = r.session_id
             WHERE s.classroom_id = ?1 AND s.fecha BETWEEN ?2 AND ?3",
        )?;
        let rows = stmt.query_map(params![req.classroom_id, desde, hasta], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in rows {
            let (sid, fecha, estado) = row?;
            records.insert((sid, fecha), estado);
        }
    }
    let counts = attendance_counts(conn, req.classroom_id, Some(&desde), Some(&hasta))?;
    Ok(AttendanceReportData {
        classroom,
        students,
        dates,
        records,
        sessions,
        counts,
    })
}

fn attendance_code(estado: &str) -> &'static str {
    match estado {
        "presente" => "P",
        "ausente" => "A",
        "retardo" => "R",
        "justificado" => "J",
        _ => "",
    }
}

pub fn attendance_xlsx(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<ReportFile> {
    let data = attendance_report_data(conn, actor, req)?;
    let school = get_school(conn)?;
    let mut wb = Workbook::new();
    let n_dates = data.dates.len() as u16;
    let first_sum_col = 2 + n_dates;
    {
        let ws = wb.add_worksheet();
        ws.set_name("Asistencia").map_err(|e| AppError::Internal(e.to_string()))?;
        let last_col = first_sum_col + 4;
        ws.merge_range(
            0,
            0,
            0,
            last_col,
            &format!("{} · {} · Lista de asistencia", school.nombre, data.classroom.nombre),
            &xf_header(),
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        ws.merge_range(
            1,
            0,
            1,
            last_col,
            &format!(
                "CCT {} · Ciclo {} · {} · Días con registro: {}",
                school.cct,
                school.ciclo_escolar,
                school.turno,
                data.dates.len()
            ),
            &Format::new().set_italic().set_font_color(XColor::RGB(0x5B6776)),
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        let hrow = 3u32;
        ws.write_string_with_format(hrow, 0, "Apellidos", &xf_header()).ok();
        ws.write_string_with_format(hrow, 1, "Nombres", &xf_header()).ok();
        for (i, fecha) in data.dates.iter().enumerate() {
            let short = fecha.get(5..).unwrap_or(fecha).replace('-', "/");
            ws.write_string_with_format(hrow, (2 + i) as u16, &short, &xf_header()).ok();
            ws.set_column_width((2 + i) as u16, 5).ok();
        }
        let sum_headers = ["Presentes", "Ausentes", "Retardos", "Justificados", "% Asist."];
        for (i, h) in sum_headers.iter().enumerate() {
            ws.write_string_with_format(hrow, first_sum_col + i as u16, *h, &xf_header()).ok();
            ws.set_column_width(first_sum_col + i as u16, 11).ok();
        }
        ws.set_column_width(0, 24).ok();
        ws.set_column_width(1, 24).ok();
        ws.set_freeze_panes(4, 2).ok();

        let f_p = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_font_color(XColor::RGB(0x0E6B57)).set_bold();
        let f_a = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_font_color(XColor::RGB(0xB42318)).set_bold();
        let f_r = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_font_color(XColor::RGB(0xB45309)).set_bold();
        let f_j = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_font_color(XColor::RGB(0x3B6FB6));
        for (ri, (sid, nombres, apellidos)) in data.students.iter().enumerate() {
            let row = (hrow + 1 + ri as u32) as u32;
            ws.write_string_with_format(row, 0, apellidos, &xf_text()).ok();
            ws.write_string_with_format(row, 1, nombres, &xf_text()).ok();
            for (i, fecha) in data.dates.iter().enumerate() {
                let est = data.records.get(&(*sid, fecha.clone())).map(|s| s.as_str()).unwrap_or("");
                let code = attendance_code(est);
                let fmt = match code {
                    "P" => &f_p,
                    "A" => &f_a,
                    "R" => &f_r,
                    "J" => &f_j,
                    _ => &xf_center(),
                };
                ws.write_string_with_format(row, (2 + i) as u16, code, fmt).ok();
            }
            let att = data.counts.get(sid).copied().unwrap_or_default();
            ws.write_number_with_format(row, first_sum_col, att.presentes as f64, &xf_center()).ok();
            ws.write_number_with_format(row, first_sum_col + 1, att.ausentes as f64, &xf_center()).ok();
            ws.write_number_with_format(row, first_sum_col + 2, att.retardos as f64, &xf_center()).ok();
            ws.write_number_with_format(row, first_sum_col + 3, att.justificados as f64, &xf_center()).ok();
            match att.pct() {
                Some(p) => ws.write_number_with_format(row, first_sum_col + 4, p, &Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_num_format("0.0")).ok(),
                None => ws.write_string_with_format(row, first_sum_col + 4, "—", &xf_center()).ok(),
            };
        }
        let legend_row = hrow + data.students.len() as u32 + 2;
        ws.merge_range(
            legend_row,
            0,
            legend_row,
            last_col,
            "P = presente · A = ausente · R = retardo · J = justificado. La asistencia se informa como referencia; no es criterio único de acreditación (Acuerdo 10/09/23).",
            &Format::new().set_italic().set_font_color(XColor::RGB(0x5B6776)),
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Sesiones").map_err(|e| AppError::Internal(e.to_string()))?;
        for (i, h) in ["Fecha", "Estado", "Método"].iter().enumerate() {
            ws.write_string_with_format(0, i as u16, *h, &xf_header()).ok();
        }
        ws.set_column_width(0, 14).ok();
        ws.set_column_width(1, 14).ok();
        ws.set_column_width(2, 12).ok();
        for (i, (fecha, estado, metodo)) in data.sessions.iter().enumerate() {
            let row = (i + 1) as u32;
            ws.write_string(row, 0, fecha).ok();
            ws.write_string(row, 1, estado).ok();
            ws.write_string(row, 2, metodo).ok();
        }
    }
    let bytes = wb.save_to_buffer().map_err(|e| AppError::Internal(format!("XLSX: {e}")))?;
    let desde = data.dates.first().cloned().unwrap_or_else(|| "sin_sesiones".into());
    let hasta = data.dates.last().cloned().unwrap_or_else(|| "sin_sesiones".into());
    let filename = format!(
        "asistencia_{}_{}_a_{}.xlsx",
        slug(&data.classroom.nombre),
        desde.replace('-', ""),
        hasta.replace('-', "")
    );
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "reporte_asistencia_xlsx",
        Some("grupo"),
        Some(&data.classroom.id.to_string()),
        &format!("desde={desde}; hasta={hasta}; alumnos={}; archivo={filename}", data.students.len()),
    )?;
    Ok(ReportFile {
        filename,
        content_type: CONTENT_TYPE_XLSX.into(),
        bytes,
    })
}

pub fn attendance_pdf(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<ReportFile> {
    let data = attendance_report_data(conn, actor, req)?;
    let school = get_school(conn)?;
    let mut pdf = Pdf::new("Reporte de asistencia", false);
    let subclass = "Reporte de asistencia";
    let subtitle = format!("{} · Ciclo {}", data.classroom.nombre, school.ciclo_escolar);
    pdf.header(&school, subclass, &subtitle);
    let desde = data.dates.first().cloned();
    let hasta = data.dates.last().cloned();
    let rango = match (&desde, &hasta) {
        (Some(a), Some(b)) => format!("Periodo consultado: {a} a {b} · {} sesión(es) registrada(s)", data.dates.len()),
        _ => "Sin sesiones de asistencia registradas en el rango seleccionado.".to_string(),
    };
    pdf.text_colored(12.0, pdf.y + 3.5, 7.8, &rango, false, C_MUTED);
    pdf.y += 8.0;
    let es_cual = data.classroom.eval_mode == "cualitativa";
    pdf.text_colored(
        12.0,
        pdf.y + 3.5,
        7.5,
        if es_cual {
            "Grupo con evaluación cualitativa: la asistencia se registra como referencia, sin usarse como criterio único de acreditación."
        } else {
            "La asistencia se registra como referencia para la reflexión docente; no es criterio único de acreditación (Acuerdo 10/09/23)."
        },
        false,
        C_MUTED,
    );
    pdf.y += 8.0;

    // Tabla resumen por alumno.
    let x0 = 12.0;
    let cols = [80.0, 38.0, 26.0, 22.0, 22.0, 22.0, 22.0, 28.0];
    let total_w: f32 = cols.iter().sum();
    let headers = ["Alumno(a)", "Asistencias", "Faltas", "Retardos", "Justif.", "Total días", "% Asistencia", "Semáforo"];
    let header_h = 7.0;
    let row_h = 5.8;
    let draw_head = |pdf: &mut Pdf, y: f32| {
        pdf.rect_fill(x0, y, total_w, header_h, C_GREEN);
        let mut x = x0;
        for (i, h) in headers.iter().enumerate() {
            pdf.text_center(x, cols[i], y + 4.7, 7.2, h, true, "#ffffff");
            x += cols[i];
        }
    };
    let head_y = pdf.y;
    draw_head(&mut pdf, head_y);
    pdf.y += header_h;
    let mut page_start_y = pdf.y;
    for (i, (sid, nombres, apellidos)) in data.students.iter().enumerate() {
        if pdf.y + row_h > pdf.h - pdf.bottom_margin - 2.0 {
            pdf.add_page();
            pdf.header(&school, "Reporte de asistencia (continuación)", &subtitle);
            pdf.y = 33.0;
            page_start_y = pdf.y;
            let head_y = pdf.y;
            draw_head(&mut pdf, head_y);
            pdf.y += header_h;
        }
        let att = data.counts.get(sid).copied().unwrap_or_default();
        if i % 2 == 1 {
            pdf.rect_fill(x0, pdf.y, total_w, row_h, C_ROW_ALT);
        }
        let name = format!("{apellidos}, {nombres}");
        let name_display = wrap_lines(&name, cols[0] - 3.0, 7.3, false).into_iter().next().unwrap_or_default();
        let mut x = x0;
        pdf.text(x + 1.5, pdf.y + 4.1, 7.3, &name_display, false);
        x += cols[0];
        let vals = [
            att.asistidos().to_string(),
            att.ausentes.to_string(),
            att.retardos.to_string(),
            att.justificados.to_string(),
            att.total().to_string(),
            att.pct().map(|p| format!("{p:.0}%")).unwrap_or_else(|| "—".into()),
        ];
        for (k, v) in vals.iter().enumerate() {
            pdf.text_center(x, cols[k + 1], pdf.y + 4.1, 7.6, v, k == 5, C_DARK);
            x += cols[k + 1];
        }
        let (semaforo, color) = match att.pct() {
            None => ("Sin datos", C_MUTED),
            Some(p) if p < 70.0 => ("Alerta alta", C_RED),
            Some(p) if p < school.alerta_asistencia => ("Atención", C_AMBER),
            Some(_) => ("En rango", C_GREEN),
        };
        pdf.text_center(x, cols[7], pdf.y + 4.1, 7.2, semaforo, true, color);
        pdf.y += row_h;
    }
    pdf.stroke_box(x0, page_start_y, total_w, pdf.y - page_start_y, 0.4, C_LINE);
    if data.students.is_empty() {
        pdf.text_colored(12.0, pdf.y + 5.0, 8.0, "El grupo no tiene alumnos activos.", false, C_MUTED);
        pdf.y += 8.0;
    }
    pdf.y += 4.0;
    pdf.text_colored(
        12.0,
        pdf.y + 3.5,
        7.0,
        &format!(
            "Alerta de asistencia del plantel: {}%. Verde: en rango · Ámbar: por debajo de la meta · Rojo: menor a 70%.",
            school.alerta_asistencia
        ),
        false,
        C_MUTED,
    );
    pdf.y += 8.0;
    pdf.signatures();
    let footer = format!(
        "AulaMX · Reporte de asistencia · {} · Generado el {}",
        school.nombre,
        Local::now().format("%d/%m/%Y %H:%M")
    );
    let bytes = pdf.finish(&footer)?;
    let filename = format!(
        "asistencia_{}_{}.pdf",
        slug(&data.classroom.nombre),
        Local::now().format("%Y%m%d")
    );
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "reporte_asistencia_pdf",
        Some("grupo"),
        Some(&data.classroom.id.to_string()),
        &format!("desde={}; hasta={}; alumnos={}; archivo={filename}", req.desde.clone().unwrap_or_default(), req.hasta.clone().unwrap_or_default(), data.students.len()),
    )?;
    Ok(ReportFile {
        filename,
        content_type: CONTENT_TYPE_PDF.into(),
        bytes,
    })
}

// ---------------------------------------------------------------------------
// Resumen ejecutivo del grupo
// ---------------------------------------------------------------------------

pub fn group_summary_pdf(conn: &Connection, actor: &UserInfo, req: &ReportRequest) -> AppResult<ReportFile> {
    if actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría no tiene acceso al resumen de desempeño.".into()));
    }
    let periodo = req.periodo.unwrap_or(1);
    let an = classroom_analytics(conn, actor, req.classroom_id, periodo)?;
    let school = get_school(conn)?;
    let periods = get_periods(conn)?;
    let periodo_nombre = periods.iter().find(|p| p.numero == periodo).map(|p| p.nombre.clone()).unwrap_or(an.periodo_nombre.clone());
    let c = &an.classroom;
    let es_cual = c.eval_mode == "cualitativa";
    let en_riesgo = an.estudiantes.iter().filter(|e| e.en_riesgo).count();
    let con_datos = an.estudiantes.iter().filter(|e| e.promedio.is_some() || e.pct_logro.is_some()).count();

    let mut pdf = Pdf::new("Resumen de desempeño", true);
    pdf.header(&school, "RESUMEN DE DESEMPEÑO", &format!("Grupo {} · {} · {}", c.nombre, periodo_nombre, school.ciclo_escolar));

    // Tarjetas de indicadores.
    let cards = [
        ("Alumnos", an.students_count.to_string(), C_GREEN),
        ("Asistencia media", an.asistencia_pct.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "—".into()), C_GREEN),
        ("Con evaluación capturada", format!("{con_datos}/{}", an.students_count), C_GREEN),
        ("En riesgo / a acompañar", en_riesgo.to_string(), if en_riesgo > 0 { C_AMBER } else { C_GREEN }),
    ];
    let card_w = (pdf.w - 24.0 - 3.0 * 4.0) / 4.0;
    let y0 = pdf.y;
    for (i, (label, value, color)) in cards.iter().enumerate() {
        let x = 12.0 + i as f32 * (card_w + 4.0);
        pdf.rect_fill(x, y0, card_w, 19.0, "#f3f6f9");
        pdf.text_colored(x + 3.0, y0 + 5.0, 7.0, label, true, C_MUTED);
        pdf.text_colored(x + 3.0, y0 + 14.5, 16.0, value, true, color);
    }
    pdf.y = y0 + 24.0;

    // Desempeño por rubro: barras horizontales.
    pdf.text_colored(12.0, pdf.y + 4.0, 9.5, if es_cual { "Porcentaje de logro por campo / taller" } else { "Promedio por campo / disciplina" }, true, C_GREEN);
    pdf.y += 7.0;
    let bar_x = 120.0;
    let bar_w = 115.0;
    for it in &an.items {
        if pdf.y + 12.0 > pdf.h - pdf.bottom_margin - 6.0 {
            pdf.add_page();
            pdf.header(&school, "RESUMEN DE DESEMPEÑO (continuación)", &format!("{} · {}", c.nombre, periodo_nombre));
            pdf.text_colored(12.0, pdf.y + 4.0, 9.5, if es_cual { "Porcentaje de logro (continúa)" } else { "Promedio por rubro (continúa)" }, true, C_GREEN);
            pdf.y += 7.0;
        }
        let name_w = 104.0;
        let display = wrap_lines(&it.nombre, name_w, 7.6, false).into_iter().next().unwrap_or_default();
        pdf.text(12.0, pdf.y + 4.0, 7.6, &display, false);
        pdf.rect_fill(bar_x, pdf.y + 0.8, bar_w, 4.4, "#e8edf2");
        let (value_txt, frac, color) = if es_cual {
            let pct = it.pct_logro.unwrap_or(0.0);
            (format!("{pct:.0}% de logro"), (pct / 100.0).clamp(0.0, 1.0), if pct >= 70.0 { C_GREEN } else if pct >= 40.0 { C_AMBER } else { C_RED })
        } else {
            let avg = it.promedio.unwrap_or(0.0);
            (format!("{avg:.1}"), ((avg - 5.0) / 5.0).clamp(0.0, 1.0), if avg >= 8.0 { C_GREEN } else if avg >= 6.0 { C_AMBER } else { C_RED })
        };
        let no_data = if es_cual { it.pct_logro.is_none() } else { it.promedio.is_none() };
        if !no_data {
            pdf.rect_fill(bar_x, pdf.y + 0.8, bar_w * frac as f32, 4.4, color);
        }
        pdf.text_colored(bar_x + bar_w + 3.0, pdf.y + 4.0, 7.8, if no_data { "Sin datos" } else { &value_txt }, true, color);
        if !it.acreditable {
            pdf.text_colored(bar_x + bar_w + 3.0, pdf.y + 7.6, 6.4, "No acreditable", false, C_MUTED);
        }
        pdf.y += 8.6;
    }
    if an.items.is_empty() {
        pdf.text_colored(12.0, pdf.y + 3.5, 7.8, "El grupo no tiene rubros evaluables.", false, C_MUTED);
        pdf.y += 6.0;
    }
    pdf.y += 3.0;

    // Alertas y acompañamiento.
    pdf.ensure(20.0);
    pdf.text_colored(12.0, pdf.y + 4.0, 9.5, "Alumnos que requieren acompañamiento", true, C_GREEN);
    pdf.y += 7.0;
    let risk: Vec<_> = an.estudiantes.iter().filter(|e| e.en_riesgo).collect();
    if risk.is_empty() {
        pdf.text_colored(12.0, pdf.y + 3.5, 7.8, "Sin alertas de desempeño o asistencia con los criterios actuales.", false, C_MUTED);
        pdf.y += 6.0;
    } else {
        for st in risk {
            let motivos = if st.motivos.is_empty() { "Revisar desempeño".to_string() } else { st.motivos.join(" · ") };
            let lines = wrap_lines(&format!("{} — {}", st.nombre, motivos), pdf.w - 24.0, 7.8, false);
            let needed = lines.len() as f32 * 3.8 + 1.8;
            pdf.ensure(needed);
            let y = pdf.wrapped(12.0, pdf.y, pdf.w - 24.0, 7.8, &format!("- {} — {}", st.nombre, motivos), false, C_DARK);
            pdf.y = y + 1.0;
        }
    }
    pdf.y += 3.0;
    pdf.ensure(24.0);
    pdf.text_colored(12.0, pdf.y + 4.0, 9.5, "Lectura pedagógica y áreas de oportunidad", true, C_GREEN);
    pdf.y += 7.0;
    let mut lowest: Vec<&ItemAnalytics> = an.items.iter().filter(|i| if es_cual { i.pct_logro.is_some() } else { i.promedio.is_some() }).collect();
    lowest.sort_by(|a, b| {
        let va = if es_cual { a.pct_logro.unwrap_or(100.0) / 100.0 } else { a.promedio.unwrap_or(10.0) / 10.0 };
        let vb = if es_cual { b.pct_logro.unwrap_or(100.0) / 100.0 } else { b.promedio.unwrap_or(10.0) / 10.0 };
        va.partial_cmp(&vb).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut lines: Vec<String> = Vec::new();
    if let Some(first) = lowest.first() {
        lines.push(format!(
            "El área con menor resultado es {} ({}: {}).",
            first.nombre,
            campo_nombre(&first.campo),
            if es_cual { format!("{:.0}% de logro", first.pct_logro.unwrap_or(0.0)) } else { format!("promedio {:.1}", first.promedio.unwrap_or(0.0)) }
        ));
    } else {
        lines.push("Aún no hay evaluaciones capturadas en el periodo para este grupo.".into());
    }
    if let Some(att) = an.asistencia_pct {
        if att < school.alerta_asistencia {
            lines.push(format!("La asistencia media ({att:.0}%) está por debajo de la meta del plantel ({:.0}%).", school.alerta_asistencia));
        } else {
            lines.push(format!("La asistencia media ({att:.0}%) se mantiene en la meta del plantel."));
        }
    }
    if es_cual {
        lines.push("La evaluación es cualitativa: fortalece la retroalimentación descriptiva por campo y, en CAM, revisa las metas de la PCA de cada alumno.".into());
    } else if en_riesgo > 0 {
        lines.push(format!("{en_riesgo} alumno(s) requieren acompañamiento; prioriza retroalimentación y planeación de apoyo antes de la siguiente evaluación."));
    } else {
        lines.push("No se identifican alumnos en riesgo con los criterios actuales; continúa la evaluación formativa y el registro de observaciones.".into());
    }
    lines.push("Este reporte es una herramienta de apoyo: la evaluación del aprendizaje es competencia del personal docente (Acuerdo 10/09/23).".into());
    for l in lines {
        pdf.y = pdf.wrapped(12.0, pdf.y, pdf.w - 24.0, 7.8, &format!("- {l}"), false, C_DARK) + 1.2;
    }
    pdf.y += 2.0;
    pdf.signatures();

    let footer = format!(
        "AulaMX · Resumen de desempeño · {} · Generado el {}",
        school.nombre,
        Local::now().format("%d/%m/%Y %H:%M")
    );
    let bytes = pdf.finish(&footer)?;
    let filename = format!(
        "resumen_{}_P{}_{}.pdf",
        slug(&c.nombre),
        periodo,
        Local::now().format("%Y%m%d")
    );
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "reporte_resumen_grupo",
        Some("grupo"),
        Some(&c.id.to_string()),
        &format!("periodo={periodo}; archivo={filename}"),
    )?;
    Ok(ReportFile {
        filename,
        content_type: CONTENT_TYPE_PDF.into(),
        bytes,
    })
}

pub fn report_history(conn: &Connection, actor: &UserInfo) -> AppResult<Vec<ReportHistoryRow>> {
    if actor.rol == ROL_SECRETARIA {
        return Ok(Vec::new());
    }
    let es_director = match actor.rol.as_str() {
        ROL_DIRECTOR | ROL_SUBDIRECTOR => true,
        ROL_DOCENTE => false,
        _ => return Err(AppError::Forbidden("Sin permiso para consultar el historial de reportes.".into())),
    };
    let mut stmt = conn.prepare(
        "SELECT id, ts, username, accion, detalle FROM audit_log
         WHERE accion LIKE 'reporte_%' AND (?1 = 1 OR username = ?2)
         ORDER BY id DESC LIMIT 60",
    )?;
    let rows = stmt.query_map(params![es_director as i64, actor.username.as_str()], |r| {
        Ok(ReportHistoryRow {
            id: r.get(0)?,
            ts: r.get(1)?,
            username: r.get(2)?,
            accion: r.get(3)?,
            detalle: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Devuelve el reporte de boletas de un alumno específico del grupo.
pub fn boleta_alumno_pdf(conn: &Connection, actor: &UserInfo, classroom_id: i64, student_id: i64, periodo: i64) -> AppResult<ReportFile> {
    boletas_pdf(
        conn,
        actor,
        &ReportRequest {
            classroom_id,
            periodo: Some(periodo),
            student_ids: Some(vec![student_id]),
            desde: None,
            hasta: None,
        },
    )
}


