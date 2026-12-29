// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;

use aulamx_core::archive::{archive_student_detail, archive_students, list_archives};
use aulamx_core::attendance::{get_attendance, save_attendance};
use aulamx_core::backup::list_backups;
use aulamx_core::classrooms::{create_classroom, get_classroom, list_classrooms};
use aulamx_core::crypto::Dek;
use aulamx_core::cycle::{close_cycle, close_preview, CloseCycleRequest, CloseStudentDecision, NewCycleInfo};
use aulamx_core::db::{get_periods, get_school, open_encrypted, read_vault, setup_installation, DB_FILENAME};
use aulamx_core::error::AppError;
use aulamx_core::grades::{get_grades, save_grades};
use aulamx_core::models::{AuthoritySetupInput, 
    AttendanceRecordInput, AttendanceSaveRequest, ClassroomInput, GradeRowInput, GradesSaveRequest, Period,
    Pca, ReportRequest, SchoolConfig, SetupRequest, StudentInput,
};
use aulamx_core::reports::boletas_pdf;
use aulamx_core::students::{create_student, get_student, set_pca};
use aulamx_core::users::{authenticate, change_password};
use rusqlite::params;

fn authorities() -> Vec<AuthoritySetupInput> {
    vec![AuthoritySetupInput { username: "autoridad".into(), nombre: "Supervisión Escolar".into(), cargo: "Supervisor".into() }]
}

fn school(tipo: &str, cam_tipo: Option<&str>, eval_mode: &str) -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela de Prueba".into(),
        cct: "09DPR9999X".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: String::new(),
        telefono: String::new(),
        responsable: "Directora".into(),
        tipo_plantel: tipo.into(),
        cam_tipo: cam_tipo.map(|s| s.to_string()),
        modalidad: "escolarizado".into(),
        ciclo_escolar: "2026-2027".into(),
        fecha_inicio: "2026-08-31".into(),
        fecha_fin: "2027-07-09".into(),
        primaria_eval_mode: eval_mode.into(),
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

fn periods(year: i32) -> Vec<Period> {
    vec![
        Period { numero: 1, nombre: "Periodo 1".into(), inicio: format!("{year}-08-31"), fin: format!("{year}-11-30") },
        Period { numero: 2, nombre: "Periodo 2".into(), inicio: format!("{year}-12-01"), fin: format!("{}-03-31", year + 1) },
        Period { numero: 3, nombre: "Periodo 3".into(), inicio: format!("{}-04-01", year + 1), fin: format!("{}-07-09", year + 1) },
    ]
}

fn next_cycle() -> NewCycleInfo {
    NewCycleInfo {
        ciclo_escolar: "2027-2028".into(),
        fecha_inicio: "2027-08-31".into(),
        fecha_fin: "2028-07-09".into(),
        periods: periods(2027),
    }
}

fn student(nombres: &str, apellidos: &str, curp: &str) -> StudentInput {
    StudentInput {
        nombres: nombres.into(),
        apellidos: apellidos.into(),
        curp: Some(curp.into()),
        fecha_nacimiento: Some("2015-03-10".into()),
        sexo: Some("F".into()),
        tutor_nombre: "Madre Ejemplo".into(),
        tutor_telefono: "5512345678".into(),
        tutor_email: "madre@example.mx".into(),
        ..Default::default()
    }
}

#[test]
fn cierre_primaria_archiva_egresados_y_reinscribe_repetidor() {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest { school: school("primaria", None, "campos"), periods: periods(2026), custodian_enrollment_code: None, authorities: authorities() },
    )
    .unwrap();
    let conn = out.conn;
    let dek = out.dek;
    let cred = out.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let diru = authenticate(&conn, "director", &cred).unwrap();
    let diru = change_password(&conn, dir.path(), &diru, &cred, "DirectoraCierre2026", &dek).unwrap();
    let c = create_classroom(
        &conn,
        &diru,
        &ClassroomInput { nombre: "6° A".into(), nivel: "primaria".into(), grado: 6, teacher_id: Some(diru.id), eval_mode: None, talleres: vec![], capacidad: Some(30), activo: None },
    )
    .unwrap();
    let s1 = create_student(&conn, &diru, c.id, &student("Ana", "Egresada Uno", "EEUU150310MDFRRN01")).unwrap();
    let s2 = create_student(&conn, &diru, c.id, &student("Beatriz", "Egresada Dos", "EEUU150310MDFRRN02")).unwrap();
    let s3 = create_student(&conn, &diru, c.id, &student("Carla", "Repitente", "EEUU150310MDFRRN03")).unwrap();

    // Datos académicos y de asistencia antes del cierre.
    let items = aulamx_core::classrooms::get_items(&conn, c.id).unwrap();
    let filas: Vec<GradeRowInput> = [&s1, &s2, &s3]
        .iter()
        .flat_map(|s| {
            items.iter().map(move |it| GradeRowInput {
                student_id: s.id,
                item_id: it.id,
                calificacion: Some(if s.id == s3.id { 6 } else { 8 }),
                nivel: None,
                observacion: Some(if s.id == s1.id { "Observación de egreso para archivo." } else { "" }.into()),
            })
        })
        .collect();
    save_grades(&conn, &diru, c.id, &GradesSaveRequest { periodo: 1, filas }).unwrap();
    let registros = vec![
        AttendanceRecordInput { student_id: s1.id, estado: "presente".into(), observacion: String::new(), metodo: None },
        AttendanceRecordInput { student_id: s2.id, estado: "retardo".into(), observacion: String::new(), metodo: None },
        AttendanceRecordInput { student_id: s3.id, estado: "ausente".into(), observacion: "Cita médica".into(), metodo: None },
    ];
    save_attendance(&conn, &diru, c.id, &AttendanceSaveRequest { fecha: "2026-09-02".into(), registros, cerrar: true }).unwrap();
    set_pca(&conn, &diru, s1.id, Pca { diagnostico: "Barrera visual".into(), apoyos: "Material ampliado".into(), ..Default::default() }).unwrap();

    // Vista previa.
    let preview = close_preview(&conn, &diru).unwrap();
    assert_eq!(preview.current_cycle, "2026-2027");
    assert_eq!(preview.next_cycle.ciclo_escolar, "2027-2028");
    assert_eq!(preview.classrooms.len(), 1);
    assert_eq!(preview.classrooms[0].default_destino, "egresar");
    assert!(preview.classrooms[0].next.is_none());
    assert_eq!(preview.classrooms[0].allowed_destinos, vec!["repetir".to_string(), "egresar".to_string()]);
    assert_eq!(preview.total_students, 3);

    // Cierre: dos egresan y una repite.
    let req = CloseCycleRequest {
        new_cycle: next_cycle(),
        decisiones: vec![
            CloseStudentDecision { student_id: s1.id, classroom_id: c.id, destino: "egresar".into(), motivo: Some("Egreso de primaria".into()) },
            CloseStudentDecision { student_id: s2.id, classroom_id: c.id, destino: "egresar".into(), motivo: None },
            CloseStudentDecision { student_id: s3.id, classroom_id: c.id, destino: "repetir".into(), motivo: None },
        ],
    };
    let resp = close_cycle(&conn, &diru, dir.path(), &dek, &req).unwrap();
    assert!(resp.ok);
    assert_eq!(resp.previous_cycle, "2026-2027");
    assert_eq!(resp.new_cycle, "2027-2028");
    assert_eq!(resp.archived, 2);
    assert_eq!(resp.repeating, 1);
    assert_eq!(resp.promoted, 0);
    assert_eq!(resp.new_classrooms, 1);
    let archive = resp.archive.clone().unwrap();
    assert_eq!(archive.students_count, 2);

    // Respaldo previo y archivo físico cifrado.
    let bdir = dir.path().join("backups");
    let backups = list_backups(&bdir);
    assert!(backups.iter().any(|b| b.label == "previo_cierre" && b.filename == resp.backup_filename));
    let archive_path = dir.path().join("archives").join(&archive.filename);
    assert!(archive_path.exists());
    let raw = fs::read(&archive_path).unwrap();
    assert!(!raw.starts_with(b"SQLite format 3\0"));
    assert!(bdir.join("archives").join(&archive.filename).exists(), "el archivo debe replicarse a la carpeta de respaldos");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(dir.path()), 0o700);
        assert_eq!(mode(&archive_path), 0o600);
        assert_eq!(mode(&dir.path().join("vault.json")), 0o600);
        assert_eq!(mode(&bdir.join(&resp.backup_filename)), 0o600);
        assert_eq!(mode(&bdir.join("archives").join(&archive.filename)), 0o600);
    }

    // La base activa quedó en el ciclo nuevo y solo conserva a la alumna que repite.
    let school_now = get_school(&conn).unwrap();
    assert_eq!(school_now.ciclo_escolar, "2027-2028");
    assert_eq!(get_periods(&conn).unwrap()[0].inicio, "2027-08-31");
    assert!(get_student(&conn, &diru, s1.id).is_err());
    assert!(get_student(&conn, &diru, s2.id).is_err());
    let s3_now = get_student(&conn, &diru, s3.id).unwrap();
    assert_ne!(s3_now.classroom_id, Some(c.id));
    let old = get_classroom(&conn, c.id).unwrap();
    assert!(!old.activo);
    let current = list_classrooms(&conn, &diru).unwrap();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].id, s3_now.classroom_id.unwrap());
    assert_eq!(current[0].ciclo_escolar, "2027-2028");
    assert_eq!(current[0].grado, 6);
    assert_eq!(current[0].nombre, "6° A");
    assert_eq!(current[0].students_count, 1);
    // El expediente de la alumna que repite conserva su historial en el aula anterior.
    assert_eq!(get_grades(&conn, &diru, c.id, 1).unwrap().estudiantes.len(), 1);
    assert_eq!(get_attendance(&conn, &diru, c.id, "2026-09-02").unwrap().registros.len(), 1);

    // Visor del archivo (solo se abre al consultarlo).
    let school_now = get_school(&conn).unwrap();
    let archives = list_archives(&conn, dir.path(), &school_now).unwrap();
    assert_eq!(archives.len(), 1);
    assert!(archives[0].disponible);
    let listed = archive_students(&conn, dir.path(), &school_now, &dek, archive.id, "").unwrap();
    assert_eq!(listed.len(), 2);
    let found = archive_students(&conn, dir.path(), &school_now, &dek, archive.id, "ana").unwrap();
    assert_eq!(found.len(), 1);
    let detail = archive_student_detail(&conn, dir.path(), &school_now, &dek, archive.id, s1.id).unwrap();
    assert_eq!(detail.student.nombre_completo, "Ana Egresada Uno");
    assert_eq!(detail.student.motivo, "Egreso de primaria");
    assert_eq!(detail.school_name, "Escuela de Prueba");
    assert_eq!(detail.grades.len(), 4);
    assert_eq!(detail.grades[0].calificacion, Some(8));
    assert_eq!(detail.grades[0].observacion, "Observación de egreso para archivo.");
    assert_eq!(detail.attendance.len(), 1);
    assert_eq!(detail.attendance[0].estado, "presente");
    assert_eq!(detail.attendance_summary.presentes, 1);
    assert_eq!(detail.pca.unwrap().diagnostico, "Barrera visual");
    // Con una DEK incorrecta el archivo no se puede abrir.
    let wrong = Dek::generate();
    assert!(archive_students(&conn, dir.path(), &school_now, &wrong, archive.id, "").is_err());

    // La búsqueda trata % y _ como literales, no como comodines, y limita su longitud.
    assert!(archive_students(&conn, dir.path(), &school_now, &dek, archive.id, "%").unwrap().is_empty());
    assert!(archive_students(&conn, dir.path(), &school_now, &dek, archive.id, "_").unwrap().is_empty());
    assert!(archive_students(&conn, dir.path(), &school_now, &dek, archive.id, &"a".repeat(101)).is_err());

    // Un registro con nombre de archivo fuera de archives/ se rechaza.
    conn.execute(
        "INSERT INTO archives(archive_uid, ciclo_escolar, label, filename, created_at, students_count, classrooms_count,
           size_bytes, sha256, key_nonce_b64, wrapped_key_b64)
         VALUES ('fakeuid', '2026-2027', 'falso', '../evil.aulamxarch', '2026-07-01T00:00:00Z', 1, 1, 10, '00', 'x', 'x')",
        [],
    )
    .unwrap();
    let fake_id = conn.last_insert_rowid();
    let list = list_archives(&conn, dir.path(), &school_now).unwrap();
    assert!(!list.iter().find(|a| a.id == fake_id).unwrap().disponible);
    assert!(archive_students(&conn, dir.path(), &school_now, &dek, fake_id, "").is_err());
    conn.execute("DELETE FROM archives WHERE id = ?1", params![fake_id]).unwrap();

    // Un archivo alterado se detecta por tamaño/huella antes de descifrarlo.
    let mut tampered = raw.clone();
    tampered.push(0);
    fs::write(&archive_path, &tampered).unwrap();
    let err = archive_students(&conn, dir.path(), &school_now, &dek, archive.id, "").unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)), "error inesperado: {err}");
    fs::write(&archive_path, &raw).unwrap();

    // La boleta de la alumna que continúa puede generarse en el ciclo nuevo sin problemas.
    let req_rep = ReportRequest { classroom_id: current[0].id, periodo: Some(1), student_ids: None, desde: None, hasta: None };
    let rep = boletas_pdf(&conn, &diru, &req_rep).unwrap();
    assert!(rep.bytes.starts_with(b"%PDF-"));

    // Reabrir la base activa (con migración idempotente) mantiene el archivo registrado.
    drop(conn);
    let conn2 = open_encrypted(&dir.path().join(DB_FILENAME), &dek).unwrap();
    let diru2 = authenticate(&conn2, "director", "DirectoraCierre2026").unwrap();
    let school2 = get_school(&conn2).unwrap();
    assert_eq!(list_archives(&conn2, dir.path(), &school2).unwrap().len(), 1);
    assert_eq!(list_classrooms(&conn2, &diru2).unwrap().len(), 1);
    let _ = read_vault(dir.path()).unwrap();
}

#[test]
fn cierre_cam_promueve_de_nivel_y_no_archiva_si_nadie_egresa() {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest { school: school("cam", Some("basico_fpt"), "campos"), periods: periods(2026), custodian_enrollment_code: None, authorities: authorities() },
    )
    .unwrap();
    let conn = out.conn;
    let dek = out.dek;
    let cred = out.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let diru = authenticate(&conn, "director", &cred).unwrap();
    let diru = change_password(&conn, dir.path(), &diru, &cred, "DirectoraCamCierre2026", &dek).unwrap();
    let c = create_classroom(
        &conn,
        &diru,
        &ClassroomInput { nombre: "3° A".into(), nivel: "preescolar".into(), grado: 3, teacher_id: Some(diru.id), eval_mode: Some("cualitativa".into()), talleres: vec![], capacidad: None, activo: None },
    )
    .unwrap();
    let s = create_student(&conn, &diru, c.id, &student("Diego", "Pasa a Primaria", "PAPM150310HDFRRN01")).unwrap();
    let preview = close_preview(&conn, &diru).unwrap();
    let next = preview.classrooms[0].next.as_ref().unwrap();
    assert_eq!((next.nivel.as_str(), next.grado), ("primaria", 1));
    assert_eq!(preview.classrooms[0].default_destino, "promover");
    let req = CloseCycleRequest {
        new_cycle: next_cycle(),
        decisiones: vec![CloseStudentDecision { student_id: s.id, classroom_id: c.id, destino: "promover".into(), motivo: None }],
    };
    let resp = close_cycle(&conn, &diru, dir.path(), &dek, &req).unwrap();
    assert_eq!(resp.promoted, 1);
    assert_eq!(resp.archived, 0);
    assert!(resp.archive.is_none());
    assert_eq!(resp.new_classrooms, 1);
    let current = list_classrooms(&conn, &diru).unwrap();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].nivel, "primaria");
    assert_eq!(current[0].grado, 1);
    assert_eq!(current[0].nombre, "1° A");
    assert_eq!(current[0].eval_mode, "cualitativa");
    let s_now = get_student(&conn, &diru, s.id).unwrap();
    assert_eq!(s_now.classroom_id, Some(current[0].id));
    assert!(list_archives(&conn, dir.path(), &get_school(&conn).unwrap()).unwrap().is_empty());
}
