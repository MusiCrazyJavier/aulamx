// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;

use aulamx_core::analytics::{classroom_analytics, dashboard, student_card};
use aulamx_core::attendance::{get_attendance, save_attendance};
use aulamx_core::backup::{
    create_backup, export_decrypted, inspect_backup, install_restored_db, list_backups, parse_header_from_upload,
    prepare_restore, unwrap_backup_key,
};
use aulamx_core::classrooms::{create_classroom, get_items, list_classrooms};
use aulamx_core::crypto::{generate_password, Dek};
use aulamx_core::custody::{enrollment_code, new_custodian_secret, public_key_of};
use aulamx_core::db::{open_encrypted, read_vault, setup_installation, write_vault, DB_FILENAME};
use aulamx_core::grades::{get_grades, save_grades};
use aulamx_core::models::{
    AttendanceRecordInput, AuthoritySetupInput, AttendanceSaveRequest, ClassroomInput, GradeRowInput, GradesSaveRequest, Period,
    ReportRequest, SchoolConfig, SetupRequest, StudentInput,
};
use aulamx_core::reports::{attendance_pdf, attendance_xlsx, boletas_pdf, grades_xlsx, group_summary_pdf};
use aulamx_core::students::{baja_student, create_student, get_student, list_students, set_pca};
use aulamx_core::users::{authenticate, change_password};

fn authorities() -> Vec<AuthoritySetupInput> {
    vec![AuthoritySetupInput { username: "autoridad".into(), nombre: "Supervisión Escolar".into(), cargo: "Supervisor".into() }]
}

fn school(tipo: &str) -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Benito Juárez".into(),
        cct: "09DPR1234X".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Escuela 123".into(),
        telefono: "5555555555".into(),
        responsable: "Directora Ana López".into(),
        tipo_plantel: tipo.into(),
        cam_tipo: if tipo == "cam" { Some("basico".into()) } else { None },
        modalidad: "escolarizado".into(),
        ciclo_escolar: "2026-2027".into(),
        fecha_inicio: "2026-08-31".into(),
        fecha_fin: "2027-07-09".into(),
        primaria_eval_mode: "campos".into(),
        face_enabled: true,
        face_threshold: 0.42,
        face_margin: 0.08,
        backup_auto: true,
        backup_dir: None,
        backup_keep: 30,
        alerta_asistencia: 80.0,
        auto_lock_minutes: 15,
    }
}

fn periods() -> Vec<Period> {
    vec![
        Period { numero: 1, nombre: "Periodo 1".into(), inicio: "2026-08-31".into(), fin: "2026-11-30".into() },
        Period { numero: 2, nombre: "Periodo 2".into(), inicio: "2026-12-01".into(), fin: "2027-03-31".into() },
        Period { numero: 3, nombre: "Periodo 3".into(), inicio: "2027-04-01".into(), fin: "2027-07-09".into() },
    ]
}

fn pdf_ok(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-") && bytes.len() > 1000
}

fn xlsx_ok(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") && bytes.len() > 1000
}

#[test]
fn flujo_completo_primaria_respaldo_y_restauracion() {
    let dir = tempfile::tempdir().unwrap();
    let secret = new_custodian_secret();
    let enr = enrollment_code(&public_key_of(&secret));
    let req = SetupRequest {
        school: school("primaria"),
        periods: periods(),
        custodian_enrollment_code: Some(enr),
        authorities: authorities(),
    };
    let outcome = setup_installation(dir.path(), &req).unwrap();
    assert!(outcome.response.custody_import_code.is_some());
    let conn = outcome.conn;
    let dek: Dek = outcome.dek.clone();

    // El archivo de base no debe contener el encabezado SQLite en claro.
    let db_bytes = fs::read(dir.path().join(DB_FILENAME)).unwrap();
    assert!(!db_bytes.starts_with(b"SQLite format 3\0"));

    let dir_cred = outcome.response.credentials.iter().find(|c| c.username == "director").unwrap();
    let doc_cred = outcome.response.credentials.iter().find(|c| c.username == "docente").unwrap();
    assert_ne!(dir_cred.password, doc_cred.password);

    // Login + cambio obligatorio de contraseñas.
    let mut director = authenticate(&conn, "director", &dir_cred.password).unwrap();
    assert!(director.must_change_password);
    director = change_password(&conn, dir.path(), &director, &dir_cred.password, "DirectoraSegura2026", &dek).unwrap();
    assert!(!director.must_change_password);
    let mut docente = authenticate(&conn, "docente", &doc_cred.password).unwrap();
    docente = change_password(&conn, dir.path(), &docente, &doc_cred.password, "DocenteSegura2026", &dek).unwrap();

    // El director crea un aula y asigna a la docente.
    let classroom = create_classroom(
        &conn,
        &director,
        &ClassroomInput {
            nombre: "5° A".into(),
            nivel: "primaria".into(),
            grado: 5,
            teacher_id: Some(docente.id),
            eval_mode: None,
            talleres: vec![],
            capacidad: Some(30),
            activo: Some(true),
        },
    )
    .unwrap();
    assert_eq!(classroom.eval_mode, "numerico_campos");
    let items = get_items(&conn, classroom.id).unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(list_classrooms(&conn, &docente).unwrap().len(), 1);

    // La docente inscribe alumnos; la secretaría inactiva no puede entrar.
    let secret_cred = outcome.response.credentials.iter().find(|c| c.username == "secretaria").unwrap();
    assert!(authenticate(&conn, "secretaria", &secret_cred.password).is_err());

    let mk = |nombres: &str, apellidos: &str, curp: &str| StudentInput {
        nombres: nombres.into(),
        apellidos: apellidos.into(),
        curp: Some(curp.into()),
        fecha_nacimiento: Some("2016-05-10".into()),
        sexo: Some("F".into()),
        tutor_nombre: "Madre Ejemplo".into(),
        tutor_telefono: "5512345678".into(),
        tutor_email: "madre@example.mx".into(),
        direccion: "Calle 1".into(),
        notas: String::new(),
        discapacidad: String::new(),
        consentimiento_biometrico: true,
    };
    let s1 = create_student(&conn, &docente, classroom.id, &mk("Ana María", "García Pérez", "GAPA160510MDFRRN01")).unwrap();
    let s2 = create_student(&conn, &docente, classroom.id, &mk("Luis Ángel", "Hernández Ruiz", "HERL150101HDFRRN02")).unwrap();
    assert_eq!(list_students(&conn, &docente, classroom.id, false).unwrap().len(), 2);
    // CURP duplicada.
    assert!(create_student(&conn, &docente, classroom.id, &mk("Otra", "Persona", "GAPA160510MDFRRN01")).is_err());
    // La docente no puede dar de baja.
    assert!(baja_student(&conn, &docente, s2.id, "Cambio de escuela").is_err());

    // Asistencia de dos días.
    for (fecha, estados) in [
        ("2026-09-01", ["presente", "ausente"]),
        ("2026-09-02", ["presente", "retardo"]),
    ] {
        let session = get_attendance(&conn, &docente, classroom.id, fecha).unwrap();
        assert!(session.registros.iter().all(|r| r.estado == "pendiente"));
        let registros = vec![
            AttendanceRecordInput { student_id: s1.id, estado: estados[0].into(), observacion: String::new(), metodo: Some("manual".into()) },
            AttendanceRecordInput { student_id: s2.id, estado: estados[1].into(), observacion: "Nota".into(), metodo: None },
        ];
        let saved = save_attendance(
            &conn,
            &docente,
            classroom.id,
            &AttendanceSaveRequest { fecha: fecha.into(), registros, cerrar: true },
        )
        .unwrap();
        assert_eq!(saved.estado, "cerrada");
    }
    let sep1 = get_attendance(&conn, &director, classroom.id, "2026-09-01").unwrap();
    assert_eq!(sep1.resumen.presentes, 1);
    assert_eq!(sep1.resumen.ausentes, 1);
    // Fecha futura rechazada.
    assert!(get_attendance(&conn, &director, classroom.id, "2099-01-01").is_ok());
    let err = save_attendance(
        &conn,
        &docente,
        classroom.id,
        &AttendanceSaveRequest { fecha: "2099-01-01".into(), registros: vec![], cerrar: false },
    );
    assert!(err.is_err());

    // Calificaciones del periodo 1.
    let filas = vec![
        GradeRowInput { student_id: s1.id, item_id: items[0].id, calificacion: Some(9), nivel: None, observacion: Some("Buen avance en expresión escrita.".into()) },
        GradeRowInput { student_id: s1.id, item_id: items[1].id, calificacion: Some(8), nivel: None, observacion: Some("Reforzar fracciones.".into()) },
        GradeRowInput { student_id: s1.id, item_id: items[2].id, calificacion: Some(9), nivel: None, observacion: None },
        GradeRowInput { student_id: s1.id, item_id: items[3].id, calificacion: Some(10), nivel: None, observacion: None },
        GradeRowInput { student_id: s2.id, item_id: items[0].id, calificacion: Some(6), nivel: None, observacion: Some("Requiere apoyo en lectura.".into()) },
        GradeRowInput { student_id: s2.id, item_id: items[1].id, calificacion: Some(5), nivel: None, observacion: None },
        GradeRowInput { student_id: s2.id, item_id: items[2].id, calificacion: Some(6), nivel: None, observacion: None },
        GradeRowInput { student_id: s2.id, item_id: items[3].id, calificacion: Some(7), nivel: None, observacion: None },
    ];
    let saved = save_grades(&conn, &docente, classroom.id, &GradesSaveRequest { periodo: 1, filas }).unwrap();
    assert_eq!(saved.estudiantes[0].celdas[0].calificacion, Some(9));
    // Fuera de escala y acceso de secretaría.
    let bad = save_grades(&conn, &docente, classroom.id, &GradesSaveRequest { periodo: 1, filas: vec![GradeRowInput { student_id: s1.id, item_id: items[0].id, calificacion: Some(11), nivel: None, observacion: None }] });
    assert!(bad.is_err());
    let _ = get_grades(&conn, &director, classroom.id, 1).unwrap();

    // Analítica.
    let dash = dashboard(&conn, &director, 1).unwrap();
    assert_eq!(dash.kpis.grupos_total, 1);
    assert_eq!(dash.grupos[0].students_count, 2);
    assert_eq!(dash.grupos[0].celdas.len(), 4);
    assert!(dash.grupos[0].celdas[0].valor.is_some());
    assert!(!dash.a_quien_falta.is_empty());
    let an = classroom_analytics(&conn, &director, classroom.id, 1).unwrap();
    assert_eq!(an.items.len(), 4);
    assert_eq!(an.items[0].promedio, Some(7.5));
    let card = student_card(&conn, &docente, s1.id).unwrap();
    assert_eq!(card.periodos[0].promedio, Some(9.0));
    assert_eq!(card.asistencia.total, 2);
    // PCA
    let pca = set_pca(&conn, &docente, s2.id, aulamx_core::models::Pca { diagnostico: "Dislexia".into(), apoyos: "Lectura en voz alta".into(), ..Default::default() }).unwrap();
    assert_eq!(pca.diagnostico, "Dislexia");
    assert_eq!(get_student(&conn, &docente, s2.id).unwrap().pca.unwrap().diagnostico, "Dislexia");

    // Reportes.
    let req_rep = ReportRequest { classroom_id: classroom.id, periodo: Some(1), student_ids: None, desde: Some("2026-09-01".into()), hasta: Some("2026-09-30".into()) };
    let boletas = boletas_pdf(&conn, &director, &req_rep).unwrap();
    assert!(pdf_ok(&boletas.bytes), "boletas PDF inválido: {} bytes", boletas.bytes.len());
    let una = boletas_pdf(&conn, &docente, &ReportRequest { student_ids: Some(vec![s2.id]), ..req_rep.clone() }).unwrap();
    assert!(pdf_ok(&una.bytes));
    let gx = grades_xlsx(&conn, &docente, &req_rep).unwrap();
    assert!(xlsx_ok(&gx.bytes));
    let ap = attendance_pdf(&conn, &docente, &req_rep).unwrap();
    assert!(pdf_ok(&ap.bytes));
    let ax = attendance_xlsx(&conn, &docente, &req_rep).unwrap();
    assert!(xlsx_ok(&ax.bytes));
    let gs = group_summary_pdf(&conn, &director, &req_rep).unwrap();
    assert!(pdf_ok(&gs.bytes));
    fs::write("/tmp/opencode/boletas_prueba.pdf", &boletas.bytes).ok();
    fs::write("/tmp/opencode/resumen_prueba.pdf", &gs.bytes).ok();
    fs::write("/tmp/opencode/asistencia_prueba.pdf", &ap.bytes).ok();
    fs::write("/tmp/opencode/calificaciones_prueba.xlsx", &gx.bytes).ok();

    // Respaldo cifrado.
    let vault = read_vault(dir.path()).unwrap().unwrap();
    let bdir = dir.path().join("backups");
    let info = create_backup(dir.path(), &bdir, &conn, &dek, &vault, "manual").unwrap();
    assert!(info.size_bytes > 1000);
    assert_eq!(list_backups(&bdir).len(), 1);
    let env_bytes = fs::read(bdir.join(&info.filename)).unwrap();
    assert!(!env_bytes.starts_with(b"SQLite format 3\0"));
    let inspected = inspect_backup(&env_bytes).unwrap();
    assert_eq!(inspected.school, "Escuela Primaria Benito Juárez");
    // Clave incorrecta no abre.
    let other_dek = Dek::generate();
    let header = parse_header_from_upload(&env_bytes).unwrap();
    assert!(unwrap_backup_key(&other_dek, &header).is_err());
    let (header2, backup_key) = aulamx_core::backup::backup_key_from_dek(&dek, &env_bytes).unwrap();
    let _ = header2;
    // Restauración en una instalación nueva con el mismo vault.
    let dir2 = tempfile::tempdir().unwrap();
    let (_, db_slice) = {
        let hlen = u32::from_le_bytes(env_bytes[10..14].try_into().unwrap()) as usize;
        (header.clone(), &env_bytes[14 + hlen..])
    };
    let (prepared, summary) = prepare_restore(dir2.path(), &header, db_slice, &backup_key, &dek).unwrap();
    assert_eq!(summary.students, 2);
    assert_eq!(summary.classrooms, 1);
    install_restored_db(dir2.path(), &prepared, &header).unwrap();
    let conn2 = open_encrypted(&dir2.path().join(DB_FILENAME), &dek).unwrap();
    let director2 = authenticate(&conn2, "director", "DirectoraSegura2026").unwrap();
    assert_eq!(director2.username, "director");
    assert_eq!(list_students(&conn2, &director2, classroom.id, false).unwrap().len(), 2);
    assert_eq!(get_grades(&conn2, &director2, classroom.id, 1).unwrap().estudiantes[0].celdas[0].calificacion, Some(9));
    let dash2 = dashboard(&conn2, &director2, 1).unwrap();
    assert_eq!(dash2.kpis.grupos_total, 1);

    // Exportación abierta solo como función explícita (la API exige llave maestra).
    // Debe omitir las plantillas biométricas en texto claro.
    conn.execute(
        "INSERT INTO face_templates(student_id, template, modelo, creado_por, creado_en)
         VALUES (?1, ?2, 'test', NULL, '2026-01-01')",
        rusqlite::params![s1.id, vec![7u8; 512]],
    )
    .unwrap();
    let plain = export_decrypted(&conn, dir.path()).unwrap();
    assert!(plain.starts_with(b"SQLite format 3\0"));
    assert!(plain.len() > 10_000);
    let export_path = dir2.path().join("export-abierta.sqlite");
    fs::write(&export_path, &plain).unwrap();
    let plain_conn = rusqlite::Connection::open(&export_path).unwrap();
    let templates: i64 = plain_conn
        .query_row("SELECT COUNT(*) FROM face_templates", [], |r| r.get(0))
        .unwrap();
    assert_eq!(templates, 0, "la exportación abierta no debe incluir plantillas faciales");
    let exported_students: i64 = plain_conn
        .query_row("SELECT COUNT(*) FROM students", [], |r| r.get(0))
        .unwrap();
    assert_eq!(exported_students, 2);
    drop(plain_conn);
    let active_templates: i64 = conn
        .query_row("SELECT COUNT(*) FROM face_templates WHERE student_id = ?1", rusqlite::params![s1.id], |r| r.get(0))
        .unwrap();
    assert_eq!(active_templates, 1, "la base activa conserva sus plantillas");
}

#[test]
fn flujo_cam_y_preescolar_cualitativos() {
    for (tipo, cam_tipo, nivel, grado, eval_mode) in [
        ("preescolar", None, "preescolar", 2, "cualitativa"),
        ("cam", Some("basico_fpt"), "primaria", 3, "cualitativa"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut sc = school(tipo);
        sc.cam_tipo = cam_tipo.map(|s| s.to_string());
        let out = setup_installation(
            dir.path(),
            &SetupRequest { school: sc, periods: periods(), custodian_enrollment_code: None, authorities: authorities() },
        )
        .unwrap();
        let conn = out.conn;
        let dek = out.dek;
        let cred = out.response.credentials.iter().find(|c| c.username == "director").unwrap();
        let diru = authenticate(&conn, "director", &cred.password).unwrap();
        let diru = change_password(&conn, dir.path(), &diru, &cred.password, "DirectoraSegura2026", &dek).unwrap();
        let dcred = out.response.credentials.iter().find(|c| c.username == "docente").unwrap();
        let doc = authenticate(&conn, "docente", &dcred.password).unwrap();
        let doc = change_password(&conn, dir.path(), &doc, &dcred.password, "DocenteSegura2026", &dek).unwrap();
        let c = create_classroom(
            &conn,
            &diru,
            &ClassroomInput {
                nombre: "Grupo A".into(),
                nivel: nivel.into(),
                grado,
                teacher_id: Some(doc.id),
                eval_mode: Some(eval_mode.into()),
                talleres: if tipo == "cam" { vec!["Panadería".into(), "Huerto".into()] } else { vec![] },
                capacidad: None,
                activo: None,
            },
        )
        .unwrap();
        assert_eq!(c.eval_mode, "cualitativa");
        let items = get_items(&conn, c.id).unwrap();
        assert_eq!(items.len(), if tipo == "cam" { 6 } else { 4 });
        let st = create_student(
            &conn,
            &doc,
            c.id,
            &StudentInput { nombres: "Niña".into(), apellidos: "Ejemplo".into(), ..Default::default() },
        )
        .unwrap();
        let filas: Vec<GradeRowInput> = items
            .iter()
            .enumerate()
            .map(|(i, it)| GradeRowInput {
                student_id: st.id,
                item_id: it.id,
                calificacion: None,
                nivel: Some(["logrado", "destacado", "en_proceso", "logrado", "logrado", "destacado"][i % 6].into()),
                observacion: Some(format!("Observación de {} en periodo 1. Avanza con apoyo visual y Participa con entusiasmo.", it.nombre)),
            })
            .collect();
        let resp = save_grades(&conn, &doc, c.id, &GradesSaveRequest { periodo: 1, filas }).unwrap();
        assert!(resp.es_cualitativo);
        assert!(resp.limites.is_none());
        // No se permiten números en cualitativo.
        let bad = save_grades(&conn, &doc, c.id, &GradesSaveRequest { periodo: 1, filas: vec![GradeRowInput { student_id: st.id, item_id: items[0].id, calificacion: Some(8), nivel: None, observacion: None }] });
        assert!(bad.is_err());
        let dash = dashboard(&conn, &diru, 1).unwrap();
        assert_eq!(dash.unidad, "porcentaje");
        assert_eq!(dash.grupos[0].celdas.len(), if tipo == "cam" { 5 } else { 4 });
        assert!(dash.grupos[0].celdas[0].valor.unwrap() > 50.0);
        let rep = boletas_pdf(&conn, &diru, &ReportRequest { classroom_id: c.id, periodo: Some(1), student_ids: None, desde: None, hasta: None }).unwrap();
        assert!(pdf_ok(&rep.bytes), "boleta cualitativa inválida");
        fs::write(format!("/tmp/opencode/boleta_{tipo}_prueba.pdf"), &rep.bytes).ok();
        let res = group_summary_pdf(&conn, &diru, &ReportRequest { classroom_id: c.id, periodo: Some(1), student_ids: None, desde: None, hasta: None }).unwrap();
        assert!(pdf_ok(&res.bytes));
    }
}

#[test]
fn director_puede_crear_y_dar_baja_y_el_vault_se_actualiza() {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest { school: school("secundaria"), periods: periods(), custodian_enrollment_code: None, authorities: authorities() },
    )
    .unwrap();
    let conn = out.conn;
    let dek = out.dek;
    let cred = out.response.credentials.iter().find(|c| c.username == "director").unwrap();
    let diru = authenticate(&conn, "director", &cred.password).unwrap();
    let diru = change_password(&conn, dir.path(), &diru, &cred.password, "DirectoraSegura2026", &dek).unwrap();
    let c = create_classroom(&conn, &diru, &ClassroomInput { nombre: "1° A".into(), nivel: "secundaria".into(), grado: 1, teacher_id: Some(diru.id), eval_mode: None, talleres: vec![], capacidad: None, activo: None }).unwrap();
    assert_eq!(c.eval_mode, "numerico_asignaturas");
    let items = get_items(&conn, c.id).unwrap();
    assert!(items.iter().any(|i| i.nombre == "Geografía"));
    let st = create_student(&conn, &diru, c.id, &StudentInput { nombres: "Alumno".into(), apellidos: "Baja".into(), consentimiento_biometrico: true, ..Default::default() }).unwrap();
    let baja = baja_student(&conn, &diru, st.id, "Se mudó de ciudad").unwrap();
    assert!(!baja.activo);
    assert_eq!(list_students(&conn, &diru, c.id, false).unwrap().len(), 0);
    assert_eq!(list_students(&conn, &diru, c.id, true).unwrap().len(), 1);
    // El vault conserva las envolturas tras cambios de contraseña.
    let vault = read_vault(dir.path()).unwrap().unwrap();
    assert_eq!(vault.wraps.len(), 3);
    write_vault(dir.path(), &vault).unwrap();
    let _ = generate_password();
}
