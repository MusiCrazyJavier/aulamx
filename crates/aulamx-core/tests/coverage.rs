// SPDX-License-Identifier: GPL-3.0-or-later
use chrono::{Duration as ChronoDuration, Local};

use aulamx_core::attendance::{get_attendance, save_attendance};
use aulamx_core::classrooms::{create_classroom, get_classroom, get_items, list_classrooms, update_classroom};
use aulamx_core::coverages::{
    create_coverage, end_coverage, list_classroom_coverages, make_coverage_permanent, CreateCoverageRequest,
    EndCoverageRequest, COVERAGE_ESTADO_ACTIVA, COVERAGE_ESTADO_CONVERTIDA, COVERAGE_ESTADO_FINALIZADA,
    COVERAGE_ESTADO_PROGRAMADA, COVERAGE_ESTADO_VENCIDA,
};
use aulamx_core::crypto::Dek;
use aulamx_core::db::setup_installation;
use aulamx_core::grades::{get_grades, save_grades};
use aulamx_core::models::{
    AttendanceRecordInput, AttendanceSaveRequest, AuthoritySetupInput, ClassroomInput, CreateUserRequest,
    GradeRowInput, GradesSaveRequest, Period, SchoolConfig, SetupRequest, StudentInput,
};
use aulamx_core::students::{create_student, get_student};
use aulamx_core::users::{authenticate, change_password, create_user, get_user_by_username};

fn school() -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Cobertura".into(),
        cct: "09DPR6666C".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Cobertura 4".into(),
        telefono: "5555555555".into(),
        responsable: "Dirección Cobertura".into(),
        tipo_plantel: "primaria".into(),
        cam_tipo: None,
        modalidad: "escolarizado".into(),
        ciclo_escolar: "2026-2027".into(),
        fecha_inicio: "2026-08-31".into(),
        fecha_fin: "2027-07-09".into(),
        primaria_eval_mode: "campos".into(),
        face_enabled: true,
        face_threshold: 0.42,
        face_margin: 0.08,
        backup_auto: false,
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

fn new_account(
    conn: &rusqlite::Connection,
    dir: &std::path::Path,
    actor: &aulamx_core::models::UserInfo,
    dek: &Dek,
    username: &str,
    nombre: &str,
    rol: &str,
    password: &str,
) -> aulamx_core::models::UserInfo {
    let created = create_user(
        conn,
        dir,
        actor,
        &CreateUserRequest {
            username: username.into(),
            nombre: nombre.into(),
            rol: rol.into(),
            valid_from: None,
            valid_until: None,
        },
        dek,
    )
    .unwrap();
    let u = authenticate(conn, username, &created.temporary_password).unwrap();
    change_password(conn, dir, &u, &created.temporary_password, password, dek).unwrap()
}

#[test]
fn coberturas_temporales_acceso_separado_y_conversion_permanente() {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest {
            school: school(),
            periods: periods(),
            custodian_enrollment_code: None,
            authorities: vec![AuthoritySetupInput {
                username: "autoridad.cob".into(),
                nombre: "Autoridad Cobertura".into(),
                cargo: "Supervisora".into(),
            }],
        },
    )
    .unwrap();
    let conn = &out.conn;
    let dek: Dek = out.dek.clone();
    let temp_dir = out.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let temp_doc = out.response.credentials.iter().find(|c| c.username == "docente").unwrap().password.clone();
    let director_u = authenticate(conn, "director", &temp_dir).unwrap();
    let director = change_password(conn, dir.path(), &director_u, &temp_dir, "DirectorCob2026!", &dek).unwrap();
    let docente_u = authenticate(conn, "docente", &temp_doc).unwrap();
    let docente1 = change_password(conn, dir.path(), &docente_u, &temp_doc, "DocenteUno2026!", &dek).unwrap();
    let docente2 = new_account(conn, dir.path(), &director, &dek, "docente2", "Docente Externo", "docente", "DocenteDos2026!");
    let subdir = new_account(conn, dir.path(), &director, &dek, "subdir", "Subdirectora Cobertura", "subdirector", "SubdirCob2026!");
    let secretaria = get_user_by_username(conn, "secretaria").unwrap().unwrap();

    let classroom = create_classroom(
        conn,
        &director,
        &ClassroomInput {
            nombre: "5° A".into(),
            nivel: "primaria".into(),
            grado: 5,
            teacher_id: Some(docente1.id),
            eval_mode: None,
            talleres: vec![],
            capacidad: Some(30),
            activo: Some(true),
        },
    )
    .unwrap();
    let student = create_student(
        conn,
        &docente1,
        classroom.id,
        &StudentInput {
            nombres: "Ana".into(),
            apellidos: "Cobertura".into(),
            curp: Some("GAPA140510MDFRRN01".into()),
            consentimiento_biometrico: false,
            ..Default::default()
        },
    )
    .unwrap();

    let today = Local::now().date_naive();
    let start = today.format("%Y-%m-%d").to_string();
    let end = (today + ChronoDuration::days(5)).format("%Y-%m-%d").to_string();
    // La secretaría no es rol académico de cobertura.
    assert!(create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: secretaria.id, start_date: start.clone(), end_date: Some(end.clone()), motivo: "".into() },
    )
    .is_err());
    // Un docente solo no puede crear coberturas.
    assert!(create_coverage(
        conn,
        &docente1,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: docente2.id, start_date: start.clone(), end_date: Some(end.clone()), motivo: "".into() },
    )
    .is_err());

    // Cobertura activa para un docente sin grupos oficiales (p. ej. maestro de otro plantel dado de alta).
    let cov = create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: docente2.id, start_date: start.clone(), end_date: Some(end.clone()), motivo: "Incapacidad temporal".into() },
    )
    .unwrap();
    assert_eq!(cov.estado, COVERAGE_ESTADO_ACTIVA);
    assert_eq!(cov.official_teacher_id, Some(docente1.id));
    let loaded = get_classroom(conn, classroom.id).unwrap();
    assert_eq!(loaded.teacher_id, Some(docente1.id), "el docente oficial no cambia");
    assert_eq!(loaded.coverage_substitute_id, Some(docente2.id));
    assert_eq!(loaded.coverage_substitute_name.as_deref(), Some("Docente Externo"));
    // Docente oficial y sustituto ven el grupo; el sustituto no tiene otros grupos.
    assert!(list_classrooms(conn, &docente1).unwrap().iter().any(|c| c.id == classroom.id));
    let covered_list = list_classrooms(conn, &docente2).unwrap();
    assert_eq!(covered_list.len(), 1);
    assert_eq!(covered_list[0].coverage_substitute_id, Some(docente2.id));
    assert_eq!(docente2.id, covered_list[0].coverage_substitute_id.unwrap());
    assert!(get_student(conn, &docente2, student.id).is_ok());

    // El sustituto captura asistencia y calificaciones en el grupo cubierto.
    let att = save_attendance(
        conn,
        &docente2,
        classroom.id,
        &AttendanceSaveRequest {
            fecha: start.clone(),
            registros: vec![AttendanceRecordInput {
                student_id: student.id,
                estado: "presente".into(),
                observacion: String::new(),
                metodo: Some("manual".into()),
            }],
            cerrar: true,
        },
    )
    .unwrap();
    assert_eq!(att.registros[0].estado, "presente");
    let items = get_items(conn, classroom.id).unwrap();
    let item = items.iter().find(|i| i.acreditable).unwrap();
    let saved = save_grades(
        conn,
        &docente2,
        classroom.id,
        &GradesSaveRequest {
            periodo: 1,
            filas: vec![GradeRowInput {
                student_id: student.id,
                item_id: item.id,
                calificacion: Some(9),
                nivel: None,
                observacion: Some("Capturado durante cobertura".into()),
            }],
        },
    )
    .unwrap();
    assert_eq!(saved.estudiantes[0].celdas.iter().find(|c| c.item_id == item.id).unwrap().calificacion, Some(9));
    // El docente oficial ve lo capturado en su grupo al revisar.
    let seen = get_grades(conn, &docente1, classroom.id, 1).unwrap();
    assert_eq!(seen.estudiantes[0].celdas.iter().find(|c| c.item_id == item.id).unwrap().calificacion, Some(9));
    let reg_by: i64 = conn
        .query_row("SELECT actualizado_por FROM grades WHERE student_id = ?1 AND item_id = ?2", [student.id, item.id], |r| r.get(0))
        .unwrap();
    assert_eq!(reg_by, docente2.id, "la trazabilidad registra al sustituto que capturó");

    // No se permite cobertura solapada.
    let overlap = create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: subdir.id, start_date: start.clone(), end_date: Some(end.clone()), motivo: "Solapada".into() },
    );
    assert!(overlap.is_err());
    // Tampoco la propia autoridad puede finalizar; debe hacerlo dirección/subdirección.
    let cov_id = cov.id;
    assert!(end_coverage(conn, &docente2, cov_id, &EndCoverageRequest { motivo: "".into() }).is_err());
    let ended = end_coverage(conn, &subdir, cov_id, &EndCoverageRequest { motivo: "Docente titular se reincorpora".into() }).unwrap();
    assert_eq!(ended.estado, COVERAGE_ESTADO_FINALIZADA);
    // Al finalizar, el sustituto pierde acceso; el docente oficial conserva su grupo y lo capturado.
    let denied = get_attendance(conn, &docente2, classroom.id, &start);
    assert!(denied.is_err());
    assert!(list_classrooms(conn, &docente2).unwrap().is_empty());
    assert!(list_classrooms(conn, &docente1).unwrap().iter().any(|c| c.id == classroom.id));
    let hist = list_classroom_coverages(conn, &docente1, classroom.id).unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].estado, COVERAGE_ESTADO_FINALIZADA);

    // Cobertura programada a futuro: existe en historial pero aún no da acceso.
    let future_start = (today + ChronoDuration::days(10)).format("%Y-%m-%d").to_string();
    let future_end = (today + ChronoDuration::days(12)).format("%Y-%m-%d").to_string();
    let fut = create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: docente2.id, start_date: future_start, end_date: Some(future_end), motivo: "Programada".into() },
    )
    .unwrap();
    assert_eq!(fut.estado, COVERAGE_ESTADO_PROGRAMADA);
    assert!(list_classrooms(conn, &docente2).unwrap().is_empty());
    assert!(get_attendance(conn, &docente2, classroom.id, &start).is_err());
    // Se puede finalizar una cobertura programada antes de que inicie.
    end_coverage(conn, &director, fut.id, &EndCoverageRequest { motivo: "Cancelada".into() }).unwrap();

    // Cobertura vencida sin finalizar: ya no da acceso y no bloquea una nueva cobertura.
    let past_start = (today - ChronoDuration::days(5)).format("%Y-%m-%d").to_string();
    let past_end = (today - ChronoDuration::days(1)).format("%Y-%m-%d").to_string();
    let expired = create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: docente2.id, start_date: past_start.clone(), end_date: Some(past_end.clone()), motivo: "Vencida".into() },
    )
    .unwrap();
    assert_eq!(expired.estado, COVERAGE_ESTADO_VENCIDA);
    assert!(list_classrooms(conn, &docente2).unwrap().is_empty());
    assert!(get_attendance(conn, &docente2, classroom.id, &start).is_err());
    let expired_list = list_classroom_coverages(conn, &director, classroom.id).unwrap();
    assert_eq!(expired_list.iter().find(|c| c.id == expired.id).unwrap().estado, COVERAGE_ESTADO_VENCIDA);

    // Cobertura activa asignada a subdirección (personal de dirección) y conversión permanente.
    // La vencida sin finalizar no impide crear esta cobertura activa.
    let cov_sub = create_coverage(
        conn,
        &director,
        classroom.id,
        &CreateCoverageRequest { substitute_user_id: subdir.id, start_date: start.clone(), end_date: None, motivo: "Cubrir y posible cambio permanente".into() },
    )
    .unwrap();
    assert_eq!(cov_sub.estado, COVERAGE_ESTADO_ACTIVA);
    assert!(get_student(conn, &subdir, student.id).is_ok());
    // El docente oficial aún conserva acceso mientras la cobertura está activa.
    assert!(get_student(conn, &docente1, student.id).is_ok());
    let (conv, updated) = make_coverage_permanent(conn, &director, cov_sub.id).unwrap();
    assert_eq!(conv.estado, COVERAGE_ESTADO_CONVERTIDA);
    assert!(conv.converted_permanent);
    assert_eq!(updated.teacher_id, Some(subdir.id));
    assert!(updated.coverage_id.is_none(), "al convertir ya no hay cobertura activa");
    // El docente original queda sin grupo; subdirección ahora es titular oficial.
    assert!(!list_classrooms(conn, &docente1).unwrap().iter().any(|c| c.id == classroom.id));
    assert!(list_classrooms(conn, &subdir).unwrap().iter().any(|c| c.id == classroom.id));
    assert!(get_student(conn, &subdir, student.id).is_ok());
    assert!(get_student(conn, &docente1, student.id).is_err());

    // Cambiar el docente oficial manualmente cierra coberturas abiertas.
    let classroom2 = create_classroom(
        conn,
        &director,
        &ClassroomInput { nombre: "6° A".into(), nivel: "primaria".into(), grado: 6, teacher_id: Some(docente1.id), eval_mode: None, talleres: vec![], capacidad: Some(30), activo: Some(true) },
    )
    .unwrap();
    create_coverage(
        conn,
        &director,
        classroom2.id,
        &CreateCoverageRequest { substitute_user_id: docente2.id, start_date: start.clone(), end_date: Some(end.clone()), motivo: "Temporal".into() },
    )
    .unwrap();
    assert!(list_classrooms(conn, &docente2).unwrap().iter().any(|c| c.id == classroom2.id));
    update_classroom(
        conn,
        &director,
        classroom2.id,
        &ClassroomInput { nombre: classroom2.nombre.clone(), nivel: classroom2.nivel.clone(), grado: classroom2.grado, teacher_id: Some(subdir.id), eval_mode: None, talleres: vec![], capacidad: Some(30), activo: Some(true) },
    )
    .unwrap();
    let closed = list_classroom_coverages(conn, &director, classroom2.id).unwrap();
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].estado, COVERAGE_ESTADO_FINALIZADA);
}
