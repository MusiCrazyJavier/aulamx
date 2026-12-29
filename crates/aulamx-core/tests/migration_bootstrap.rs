// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::Connection;

use aulamx_core::authority::{
    activate_authority, count_all_authorities, manage_authority_account, AuthorityActCommon,
    ManageAuthorityRequest, WitnessCredentials,
};
use aulamx_core::crypto::Dek;
use aulamx_core::db::{configure_connection, init_schema, schema_version, setup_installation};
use aulamx_core::models::{
    AuthoritySetupInput, CreateUserRequest, Period, SchoolConfig, SetupRequest,
};
use aulamx_core::users::{authenticate, change_password, create_user, get_user_by_username};

fn school() -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Migración".into(),
        cct: "09DPR9999X".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Prueba 3".into(),
        telefono: "5555555555".into(),
        responsable: "Dirección de Prueba".into(),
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

fn witnesses() -> (WitnessCredentials, WitnessCredentials) {
    (
        WitnessCredentials { username: "docente".into(), password: "DocenteBoot2026!".into() },
        WitnessCredentials { username: "docente2".into(), password: "Docente2Boot2026!".into() },
    )
}

fn common(w1: &WitnessCredentials, w2: &WitnessCredentials) -> AuthorityActCommon {
    AuthorityActCommon {
        motivo: "Alta inicial de autoridad en instalación existente".into(),
        doc_ref: "OFICIO/MIG/2026-01".into(),
        doc_resguardo: "Archivo escolar".into(),
        evidence_base64: None,
        testigo1: Some(w1.clone()),
        testigo2: Some(w2.clone()),
    }
}

#[test]
fn migra_esquema_v2_a_v3_conservando_datos_y_roles_nuevos() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("aulamx.db");
    let dek = Dek::generate();
    let conn = Connection::open(&db_path).unwrap();
    configure_connection(&conn, &dek).unwrap();
    conn.execute_batch(
        r#"
PRAGMA foreign_keys = ON;
CREATE TABLE users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  nombre TEXT NOT NULL,
  rol TEXT NOT NULL CHECK (rol IN ('director','docente','secretaria')),
  password_hash TEXT NOT NULL,
  activo INTEGER NOT NULL DEFAULT 1,
  must_change_password INTEGER NOT NULL DEFAULT 1,
  valid_from TEXT,
  valid_until TEXT,
  last_login TEXT,
  created_at TEXT NOT NULL
);
INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
VALUES ('director', 'Directora Existente', 'director', 'hash-prueba', 1, 0, '2026-01-01T00:00:00Z');
CREATE TABLE legacy_ref (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER NOT NULL REFERENCES users(id)
);
INSERT INTO legacy_ref(user_id) VALUES (1);
"#,
    )
    .unwrap();
    init_schema(&conn).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 5);

    // El usuario y la referencia previa se conservan.
    let nombre: String = conn
        .query_row("SELECT nombre FROM users WHERE id = 1", [], |r| r.get(0))
        .unwrap();
    assert_eq!(nombre, "Directora Existente");
    let ref_name: String = conn
        .query_row(
            "SELECT u.username FROM legacy_ref r JOIN users u ON u.id = r.user_id WHERE r.id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ref_name, "director");

    // El CHECK migrado admite los roles nuevos y rechaza roles inválidos.
    conn.execute(
        "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
         VALUES ('autoridad', 'Autoridad Nueva', 'autoridad', 'x', 1, 0, '2026-01-02T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
         VALUES ('subdir', 'Subdirección Nueva', 'subdirector', 'x', 1, 0, '2026-01-02T00:00:00Z')",
        [],
    )
    .unwrap();
    assert!(conn
        .execute(
            "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
             VALUES ('malo', 'Rol Malo', 'superadmin', 'x', 1, 0, '2026-01-02T00:00:00Z')",
            [],
        )
        .is_err());

    // Sin violaciones de llaves foráneas y migración idempotente.
    let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
    let violations = stmt.query_map([], |_| Ok(())).unwrap().count();
    assert_eq!(violations, 0);
    init_schema(&conn).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 5);
}

#[test]
fn director_registra_primera_autoridad_solo_en_instalacion_sin_autoridades() {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest {
            school: school(),
            periods: periods(),
            custodian_enrollment_code: None,
            authorities: vec![AuthoritySetupInput {
                username: "autoridad.vieja".into(),
                nombre: "Autoridad Existente".into(),
                cargo: "Supervisora".into(),
            }],
        },
    )
    .unwrap();
    let conn = &out.conn;
    let dek: Dek = out.dek.clone();
    let dir_temp = out.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let doc_temp = out.response.credentials.iter().find(|c| c.username == "docente").unwrap().password.clone();

    let mut director = authenticate(conn, "director", &dir_temp).unwrap();
    director = change_password(conn, dir.path(), &director, &dir_temp, "DirectorBoot2026!", &dek).unwrap();
    let docente = authenticate(conn, "docente", &doc_temp).unwrap();
    let _docente = change_password(conn, dir.path(), &docente, &doc_temp, "DocenteBoot2026!", &dek).unwrap();
    let created = create_user(
        conn,
        dir.path(),
        &director,
        &CreateUserRequest {
            username: "docente2".into(),
            nombre: "Docente Testigo Dos".into(),
            rol: "docente".into(),
            valid_from: None,
            valid_until: None,
        },
        &dek,
    )
    .unwrap();
    let d2 = authenticate(conn, "docente2", &created.temporary_password).unwrap();
    let _d2 = change_password(conn, dir.path(), &d2, &created.temporary_password, "Docente2Boot2026!", &dek).unwrap();

    // Simula una instalación anterior a la Fase 1: sin cuentas de autoridad.
    conn.execute_batch(
        "DELETE FROM authority_activations;
         DELETE FROM authority_profiles;
         DELETE FROM users WHERE rol = 'autoridad';",
    )
    .unwrap();
    assert_eq!(count_all_authorities(conn).unwrap(), 0);

    let (w1, w2) = witnesses();
    // Sin dos testigos no se crea.
    assert!(manage_authority_account(
        conn,
        &director,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad.nueva".into()),
            nombre: Some("Autoridad Inicial".into()),
            cargo: Some("Supervisora de zona".into()),
            common: AuthorityActCommon::default(),
        },
    )
    .is_err());
    // Con dos testigos, la dirección puede crear la primera autoridad.
    let res = manage_authority_account(
        conn,
        &director,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad.nueva".into()),
            nombre: Some("Autoridad Inicial".into()),
            cargo: Some("Supervisora de zona".into()),
            common: common(&w1, &w2),
        },
    )
    .unwrap();
    let code = res.activation_code.clone().unwrap();
    assert!(code.starts_with("AMXA1."));
    assert_eq!(count_all_authorities(conn).unwrap(), 1);
    let nueva = get_user_by_username(conn, "autoridad.nueva").unwrap().unwrap();
    assert_eq!(nueva.rol, "autoridad");
    assert!(!nueva.must_change_password);
    // La dirección ya no puede crear una segunda autoridad por esta vía.
    assert!(manage_authority_account(
        conn,
        &director,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad.otra".into()),
            nombre: Some("Otra Autoridad".into()),
            cargo: Some("Jefa de sector".into()),
            common: common(&w1, &w2),
        },
    )
    .is_err());
    // La autoridad creada activa su contraseña y puede operar.
    activate_authority(conn, "autoridad.nueva", &code, "AutoridadNueva2026!").unwrap();
    let authority = authenticate(conn, "autoridad.nueva", "AutoridadNueva2026!").unwrap();
    assert_eq!(authority.rol, "autoridad");
    let acts = aulamx_core::authority::list_authority_acts(conn).unwrap();
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].tipo, "alta_autoridad");
    assert_eq!(acts[0].created_by_rol, "director");
    assert_eq!(acts[0].witness1.as_ref().unwrap().username, "docente");
    assert_eq!(acts[0].witness2.as_ref().unwrap().username, "docente2");
}
