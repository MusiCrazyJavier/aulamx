// SPDX-License-Identifier: GPL-3.0-or-later
use std::io::Cursor;

use aulamx_core::authority::{
    activate_authority, assign_director, authority_has_pending_activation, count_active_authorities,
    get_authority_act_evidence, hash_activation_code, list_authority_acts, list_authority_staff,
    manage_authority_account, AssignDirectorRequest, AuthorityActCommon, ManageAuthorityRequest,
    WitnessCredentials,
};
use aulamx_core::backup::export_decrypted;
use aulamx_core::crypto::Dek;
use aulamx_core::db::{read_vault, setup_installation};
use aulamx_core::models::{
    AuthoritySetupInput, CreateUserRequest, Period, SchoolConfig, SetupRequest, UpdateUserRequest,
};
use aulamx_core::users::{
    active_directors, authenticate, change_password, create_user, get_user, get_user_by_username,
    update_user, verify_vault_matches_db,
};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rusqlite::Connection;

fn school() -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Autoridad".into(),
        cct: "09DPR8888X".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Prueba 2".into(),
        telefono: "5555555555".into(),
        responsable: "Autoridad de Prueba".into(),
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

fn png_data_url() -> String {
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(12, 12, Rgb([40, 120, 90])));
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    format!("data:image/png;base64,{}", STANDARD.encode(buf.into_inner()))
}

fn witnesses() -> (WitnessCredentials, WitnessCredentials) {
    (
        WitnessCredentials { username: "secretaria".into(), password: "SecretariaClave2026!".into() },
        WitnessCredentials { username: "subdir".into(), password: "SubdirectorClave2026!".into() },
    )
}

fn common(w1: &WitnessCredentials, w2: &WitnessCredentials, evidence: Option<String>) -> AuthorityActCommon {
    AuthorityActCommon {
        motivo: "Acto de prueba con dos testigos".into(),
        doc_ref: "OFICIO/TEST/2026-01".into(),
        doc_resguardo: "Carpeta de actas, archivo escolar".into(),
        evidence_base64: evidence,
        testigo1: Some(w1.clone()),
        testigo2: Some(w2.clone()),
    }
}

#[test]
fn autoridades_testigos_direccion_unica_y_evidencia() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup_installation(
        dir.path(),
        &SetupRequest {
            school: school(),
            periods: periods(),
            custodian_enrollment_code: None,
            authorities: vec![AuthoritySetupInput {
                username: "autoridad".into(),
                nombre: "Supervisora Escolar".into(),
                cargo: "Supervisora de zona".into(),
            }],
        },
    )
    .unwrap();
    assert_eq!(outcome.response.authorities_created.len(), 1);
    let conn = &outcome.conn;
    let dek: Dek = outcome.dek.clone();
    let vault = read_vault(dir.path()).unwrap().unwrap();
    // Las autoridades no tienen envoltura de DEK.
    assert!(vault.find_wrap("autoridad").is_none());
    verify_vault_matches_db(conn, &vault).unwrap();

    let director_temp = outcome.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let docente_temp = outcome.response.credentials.iter().find(|c| c.username == "docente").unwrap().password.clone();
    let secret_temp = outcome.response.credentials.iter().find(|c| c.username == "secretaria").unwrap().password.clone();

    let mut director = authenticate(conn, "director", &director_temp).unwrap();
    director = change_password(conn, dir.path(), &director, &director_temp, "DirectorInicial2026!", &dek).unwrap();
    let director_id = director.id;
    let docente = get_user_by_username(conn, "docente").unwrap().unwrap();
    let _docente = {
        let u = authenticate(conn, "docente", &docente_temp).unwrap();
        change_password(conn, dir.path(), &u, &docente_temp, "DocenteClave2026!", &dek).unwrap()
    };
    let docente_creds = WitnessCredentials { username: "docente".into(), password: "DocenteClave2026!".into() };

    // Activa secretaría y crea subdirección: serán los dos testigos.
    let secretaria = get_user_by_username(conn, "secretaria").unwrap().unwrap();
    director = update_user(
        conn,
        &director,
        secretaria.id,
        &UpdateUserRequest {
            nombre: secretaria.nombre.clone(),
            rol: "secretaria".into(),
            activo: true,
            valid_from: None,
            valid_until: None,
        },
    )
    .unwrap();
    let sec_temp_user = authenticate(conn, "secretaria", &secret_temp).unwrap();
    let _secretaria = change_password(conn, dir.path(), &sec_temp_user, &secret_temp, "SecretariaClave2026!", &dek).unwrap();
    let created_sub = create_user(
        conn,
        dir.path(),
        &director,
        &CreateUserRequest {
            username: "subdir".into(),
            nombre: "Subdirector de Apoyo".into(),
            rol: "subdirector".into(),
            valid_from: None,
            valid_until: None,
        },
        &dek,
    )
    .unwrap();
    let sub_temp_user = authenticate(conn, "subdir", &created_sub.temporary_password).unwrap();
    let _subdir = change_password(conn, dir.path(), &sub_temp_user, &created_sub.temporary_password, "SubdirectorClave2026!", &dek).unwrap();

    // Activación de autoridad: código de un solo uso, sin caducidad, guardado como hash.
    let auth_code = outcome.response.authorities_created[0].activation_code.clone();
    assert!(auth_code.starts_with("AMXA1."));
    let auth_user = activate_authority(conn, "autoridad", &auth_code, "AutoridadClave2026!").unwrap();
    assert_eq!(auth_user.rol, "autoridad");
    assert!(!auth_user.must_change_password);
    assert!(!authority_has_pending_activation(conn, auth_user.id).unwrap());
    assert!(activate_authority(conn, "autoridad", &auth_code, "OtraClave2026!").is_err());
    let authority = authenticate(conn, "autoridad", "AutoridadClave2026!").unwrap();
    let (w1, w2) = witnesses();

    // Errores de testigos: la dirección no cambia y no se asienta acta.
    let base_req = |common: AuthorityActCommon| AssignDirectorRequest {
        accion: "promover".into(),
        user_id: Some(docente.id),
        username: None,
        nombre: None,
        common,
    };
    let dup = AssignDirectorRequest { common: common(&w1, &w1, None), ..base_req(common(&w1, &w2, None)) };
    assert!(assign_director(conn, dir.path(), &authority, &dup, &dek).is_err());
    let wrong_pass = WitnessCredentials { username: "secretaria".into(), password: "Incorrecta2026!".into() };
    assert!(assign_director(conn, dir.path(), &authority, &base_req(common(&wrong_pass, &w2, None)), &dek).is_err());
    assert!(assign_director(conn, dir.path(), &authority, &base_req(common(&docente_creds, &w2, None)), &dek).is_err());
    assert!(assign_director(conn, dir.path(), &authority, &base_req(common(&w1, &docente_creds, None)), &dek).is_err());
    let authority_as_witness = WitnessCredentials { username: "autoridad".into(), password: "AutoridadClave2026!".into() };
    assert!(assign_director(conn, dir.path(), &authority, &base_req(common(&authority_as_witness, &w2, None)), &dek).is_err());
    assert_eq!(active_directors(conn).unwrap(), 1);
    assert!(list_authority_acts(conn).unwrap().is_empty());

    // Asignación con dos testigos y evidencia fotográfica.
    let evidence_url = png_data_url();
    let res = assign_director(conn, dir.path(), &authority, &base_req(common(&w1, &w2, Some(evidence_url))), &dek).unwrap();
    assert!(res.ok);
    assert_eq!(res.director_user_id, docente.id);
    assert_eq!(res.director_username, "docente");
    assert!(!res.temporary_password.is_empty());
    assert!(res.inhabilitados.iter().any(|d| d.id == director_id));
    assert_eq!(res.testigos.len(), 2);
    assert!(!res.evidence_sha256.is_empty());
    assert_eq!(active_directors(conn).unwrap(), 1);
    assert!(!get_user(conn, director_id).unwrap().activo);
    let nuevo_director = get_user(conn, docente.id).unwrap();
    assert_eq!(nuevo_director.rol, "director");
    assert!(nuevo_director.activo);
    assert!(nuevo_director.must_change_password);

    let acts = list_authority_acts(conn).unwrap();
    assert_eq!(acts.len(), 1);
    let act = &acts[0];
    assert_eq!(act.tipo, "asignar_director");
    assert_eq!(act.created_by_username, "autoridad");
    assert_eq!(act.target_username.as_deref(), Some("docente"));
    assert_eq!(act.motivo, "Acto de prueba con dos testigos");
    assert_eq!(act.doc_ref, "OFICIO/TEST/2026-01");
    assert!(act.evidence_disponible);
    assert_eq!(act.witness1.as_ref().unwrap().username, "secretaria");
    assert_eq!(act.witness2.as_ref().unwrap().username, "subdir");
    assert_eq!(act.witness1.as_ref().unwrap().rol, "secretaria");
    assert_eq!(act.witness2.as_ref().unwrap().rol, "subdirector");
    let ev = get_authority_act_evidence(conn, act.id).unwrap();
    assert_eq!(ev.mime, "image/jpeg");
    assert_eq!(ev.sha256, act.evidence_sha256);
    assert!(STANDARD.decode(&ev.base64).unwrap().len() > 100);

    // Restitución de la dirección inhabilitada: vuelve a haber un solo director activo.
    let res_rest = assign_director(
        conn,
        dir.path(),
        &authority,
        &AssignDirectorRequest {
            accion: "restituir".into(),
            user_id: Some(director_id),
            username: None,
            nombre: None,
            common: common(&w1, &w2, None),
        },
        &dek,
    )
    .unwrap();
    assert_eq!(res_rest.director_user_id, director_id);
    assert_eq!(active_directors(conn).unwrap(), 1);
    assert!(!get_user(conn, docente.id).unwrap().activo);
    let restituido = get_user(conn, director_id).unwrap();
    assert!(restituido.activo);
    assert!(restituido.must_change_password);
    let acts = list_authority_acts(conn).unwrap();
    assert_eq!(acts.len(), 2);
    assert_eq!(acts[0].tipo, "restituir_director");

    // El director restituido cambia su contraseña, crea un docente y entrega la dirección.
    let restituido = change_password(conn, dir.path(), &restituido, &res_rest.temporary_password, "DirectoraRestituida2026!", &dek).unwrap();
    let created_doc = create_user(
        conn,
        dir.path(),
        &restituido,
        &CreateUserRequest {
            username: "docente2".into(),
            nombre: "Docente Sucesora".into(),
            rol: "docente".into(),
            valid_from: None,
            valid_until: None,
        },
        &dek,
    )
    .unwrap();
    let docente2_user = authenticate(conn, "docente2", &created_doc.temporary_password).unwrap();
    let docente2 = change_password(conn, dir.path(), &docente2_user, &created_doc.temporary_password, "Docente2Clave2026!", &dek).unwrap();
    let entrega = assign_director(
        conn,
        dir.path(),
        &restituido,
        &AssignDirectorRequest {
            accion: "promover".into(),
            user_id: Some(docente2.id),
            username: None,
            nombre: None,
            common: common(&w1, &w2, None),
        },
        &dek,
    )
    .unwrap();
    assert_eq!(entrega.director_user_id, docente2.id);
    assert!(entrega.inhabilitados.iter().any(|d| d.id == director_id));
    assert_eq!(active_directors(conn).unwrap(), 1);
    assert!(!get_user(conn, director_id).unwrap().activo);
    assert_eq!(get_user(conn, docente2.id).unwrap().rol, "director");
    let acts = list_authority_acts(conn).unwrap();
    assert_eq!(acts[0].tipo, "entrega_director");

    // Un director no puede restituir ni gestionar cuentas de autoridad.
    let activo = get_user(conn, docente2.id).unwrap();
    let restituir_prohibido = assign_director(
        conn,
        dir.path(),
        &activo,
        &AssignDirectorRequest {
            accion: "restituir".into(),
            user_id: Some(director_id),
            username: None,
            nombre: None,
            common: common(&w1, &w2, None),
        },
        &dek,
    );
    assert!(restituir_prohibido.is_err());
    let autoridad_prohibida = manage_authority_account(
        conn,
        &activo,
        &ManageAuthorityRequest {
            accion: "cesar".into(),
            user_id: Some(authority.id),
            username: None,
            nombre: None,
            cargo: None,
            common: common(&w1, &w2, None),
        },
    );
    assert!(autoridad_prohibida.is_err());

    // Gestión de autoridades: alta, límite de 3 activas, cese, reactivación y nuevo código.
    let alta2 = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad2".into()),
            nombre: Some("Segunda Autoridad".into()),
            cargo: Some("Jefa de sector".into()),
            common: common(&w1, &w2, None),
        },
    )
    .unwrap();
    let code2 = alta2.activation_code.clone().unwrap();
    assert!(code2.starts_with("AMXA1."));
    let stored: String = conn
        .query_row("SELECT code_hash FROM authority_activations WHERE user_id = ?1", [alta2.user_id], |r| r.get(0))
        .unwrap();
    assert_ne!(stored, code2);
    assert_eq!(stored, hash_activation_code(&code2));
    assert!(!stored.contains(&code2));
    assert!(activate_authority(conn, "autoridad2", "AMXA1.INCORRECTO", "Autoridad2Clave2026!").is_err());
    activate_authority(conn, "autoridad2", &code2, "Autoridad2Clave2026!").unwrap();
    assert!(activate_authority(conn, "autoridad2", &code2, "OtraAutoridad2Clave2026!").is_err());
    assert!(authenticate(conn, "autoridad2", "Autoridad2Clave2026!").is_ok());

    let alta3 = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad3".into()),
            nombre: Some("Tercera Autoridad".into()),
            cargo: Some("Encargada de servicios".into()),
            common: common(&w1, &w2, None),
        },
    )
    .unwrap();
    assert!(alta3.activation_code.is_some());
    assert_eq!(count_active_authorities(conn).unwrap(), 3);
    let alta4 = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "crear".into(),
            user_id: None,
            username: Some("autoridad4".into()),
            nombre: Some("Cuarta Autoridad".into()),
            cargo: Some("Supervisora".into()),
            common: common(&w1, &w2, None),
        },
    );
    assert!(alta4.is_err());

    let staff = list_authority_staff(conn).unwrap();
    assert_eq!(staff.iter().filter(|s| s.rol == "autoridad" && s.activo).count(), 3);
    assert_eq!(staff.iter().find(|s| s.username == "autoridad3").unwrap().pendiente_activacion, true);

    // No puede cesarse a sí misma.
    let auto_cese = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "cesar".into(),
            user_id: Some(authority.id),
            username: None,
            nombre: None,
            cargo: None,
            common: common(&w1, &w2, None),
        },
    );
    assert!(auto_cese.is_err());

    // Cese de autoridad2 y reactivación con código nuevo; el código anterior queda inválido.
    manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "cesar".into(),
            user_id: Some(alta2.user_id),
            username: None,
            nombre: None,
            cargo: None,
            common: common(&w1, &w2, None),
        },
    )
    .unwrap();
    assert!(!get_user(conn, alta2.user_id).unwrap().activo);
    assert!(authenticate(conn, "autoridad2", "Autoridad2Clave2026!").is_err());
    let react = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "reactivar".into(),
            user_id: Some(alta2.user_id),
            username: None,
            nombre: None,
            cargo: None,
            common: common(&w1, &w2, None),
        },
    )
    .unwrap();
    let code_react = react.activation_code.clone().unwrap();
    assert_ne!(code_react, code2);
    assert!(activate_authority(conn, "autoridad2", &code2, "Autoridad2React2026!").is_err());
    activate_authority(conn, "autoridad2", &code_react, "Autoridad2React2026!").unwrap();
    assert!(authenticate(conn, "autoridad2", "Autoridad2React2026!").is_ok());

    // Regenerar código invalida contraseña y código previos.
    let regen = manage_authority_account(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "codigo".into(),
            user_id: Some(alta2.user_id),
            username: None,
            nombre: None,
            cargo: None,
            common: common(&w1, &w2, None),
        },
    )
    .unwrap();
    let code_regen = regen.activation_code.clone().unwrap();
    assert_ne!(code_regen, code_react);
    assert!(authenticate(conn, "autoridad2", "Autoridad2React2026!").is_err());
    assert!(activate_authority(conn, "autoridad2", &code_react, "Autoridad2Final2026!").is_err());
    activate_authority(conn, "autoridad2", &code_regen, "Autoridad2Final2026!").unwrap();
    assert!(authenticate(conn, "autoridad2", "Autoridad2Final2026!").is_ok());

    // La exportación abierta no incluye evidencia ni códigos de activación.
    let exported = export_decrypted(conn, dir.path()).unwrap();
    let export_path = dir.path().join("export-test.sqlite");
    std::fs::write(&export_path, &exported).unwrap();
    let plain = Connection::open(&export_path).unwrap();
    let ev_count: i64 = plain.query_row("SELECT COUNT(*) FROM authority_act_documents", [], |r| r.get(0)).unwrap();
    assert_eq!(ev_count, 0);
    let activ_count: i64 = plain.query_row("SELECT COUNT(*) FROM authority_activations", [], |r| r.get(0)).unwrap();
    assert_eq!(activ_count, 0);
    let hashes: i64 = plain.query_row("SELECT COUNT(*) FROM authority_acts WHERE evidence_sha256 <> ''", [], |r| r.get(0)).unwrap();
    assert_eq!(hashes, 0);
    let acts_kept: i64 = plain.query_row("SELECT COUNT(*) FROM authority_acts", [], |r| r.get(0)).unwrap();
    assert!(acts_kept >= 3);
}
