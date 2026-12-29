// SPDX-License-Identifier: GPL-3.0-or-later
use aulamx_core::authority::{
    activate_authority_with_recovery, count_activated_authorities, list_authority_acts,
    recover_authority_with_code, regenerate_recovery_codes, AssignDirectorRequest, AuthorityActCommon,
    ManageAuthorityRequest,
};
use aulamx_core::authority_requests::{
    cancel_request, create_authority_request, create_director_request, create_rescue_request,
    execute_request, get_request_evidence, list_my_requests, list_pending_for_witness, sign_request,
    SignRequestExecution, REQUEST_STATUS_EJECUTADA, REQUEST_STATUS_FIRMADA, REQUEST_STATUS_RECHAZADA,
};
use aulamx_core::backup::export_decrypted;
use aulamx_core::crypto::Dek;
use aulamx_core::db::setup_installation;
use aulamx_core::models::{
    AuthoritySetupInput, CreateUserRequest, Period, SchoolConfig, SetupRequest, UpdateUserRequest,
};
use aulamx_core::users::{
    active_directors, authenticate, change_password, create_user, get_user, get_user_by_username, update_user,
};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rusqlite::Connection;
use std::io::Cursor;

fn school() -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Firma".into(),
        cct: "09DPR7777F".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Firma 3".into(),
        telefono: "5555555555".into(),
        responsable: "Dirección Firma".into(),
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
    let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(10, 10, Rgb([30, 110, 80])));
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    format!("data:image/png;base64,{}", STANDARD.encode(buf.into_inner()))
}

fn setup_with(authorities: &[(&str, &str, &str)]) -> (tempfile::TempDir, aulamx_core::db::SetupOutcome) {
    let dir = tempfile::tempdir().unwrap();
    let out = setup_installation(
        dir.path(),
        &SetupRequest {
            school: school(),
            periods: periods(),
            custodian_enrollment_code: None,
            authorities: authorities
                .iter()
                .map(|(u, n, c)| AuthoritySetupInput { username: (*u).into(), nombre: (*n).into(), cargo: (*c).into() })
                .collect(),
        },
    )
    .unwrap();
    (dir, out)
}

fn prep_with_subdir(
    conn: &Connection,
    data_dir: &std::path::Path,
    out: &aulamx_core::db::SetupOutcome,
) -> (
    aulamx_core::models::UserInfo,
    aulamx_core::models::UserInfo,
    aulamx_core::models::UserInfo,
    aulamx_core::models::UserInfo,
) {
    let temp_dir = out.response.credentials.iter().find(|c| c.username == "director").unwrap().password.clone();
    let temp_doc = out.response.credentials.iter().find(|c| c.username == "docente").unwrap().password.clone();
    let temp_sec = out.response.credentials.iter().find(|c| c.username == "secretaria").unwrap().password.clone();
    let director = authenticate(conn, "director", &temp_dir).unwrap();
    let director = change_password(conn, data_dir, &director, &temp_dir, "DirectorFirma2026!", &out.dek).unwrap();
    let docente_u = authenticate(conn, "docente", &temp_doc).unwrap();
    let docente = change_password(conn, data_dir, &docente_u, &temp_doc, "DocenteFirma2026!", &out.dek).unwrap();
    let sec = get_user_by_username(conn, "secretaria").unwrap().unwrap();
    let _sec_updated = update_user(
        conn,
        &director,
        sec.id,
        &UpdateUserRequest { nombre: sec.nombre.clone(), rol: "secretaria".into(), activo: true, valid_from: None, valid_until: None },
    )
    .unwrap();
    let sec_u = authenticate(conn, "secretaria", &temp_sec).unwrap();
    let secretaria = change_password(conn, data_dir, &sec_u, &temp_sec, "SecretariaFirma2026!", &out.dek).unwrap();
    let created = create_user(
        conn,
        data_dir,
        &director,
        &CreateUserRequest {
            username: "subdir".into(),
            nombre: "Subdirectora Firma".into(),
            rol: "subdirector".into(),
            valid_from: None,
            valid_until: None,
        },
        &out.dek,
    )
    .unwrap();
    let sub_u = authenticate(conn, "subdir", &created.temporary_password).unwrap();
    let subdir = change_password(conn, data_dir, &sub_u, &created.temporary_password, "SubdirectoraFirma2026!", &out.dek).unwrap();
    (director, docente, secretaria, subdir)
}

#[test]
fn firmas_por_sesion_recuperacion_y_promocion_de_subdireccion() {
    let (dir, out) = setup_with(&[("autoridad", "Autoridad Firma", "Supervisora")]);
    let conn = &out.conn;
    let dek: Dek = out.dek.clone();
    let (director, docente, secretaria, subdir) = prep_with_subdir(conn, dir.path(), &out);
    let code = out.response.authorities_created[0].activation_code.clone();
    let (authority, recovery) = activate_authority_with_recovery(conn, "autoridad", &code, "AutoridadFirma2026!").unwrap();
    assert_eq!(authority.rol, "autoridad");
    assert_eq!(recovery.len(), 5);
    assert!(recovery.iter().all(|c| c.starts_with("AMXRC1.")));
    let stored_hashes: Vec<String> = conn
        .prepare("SELECT code_hash FROM authority_recovery_codes WHERE user_id = ?1")
        .unwrap()
        .query_map([authority.id], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(stored_hashes.len(), 5);
    assert!(stored_hashes.iter().all(|h| !h.contains("AMXRC1.")));
    assert!(stored_hashes.iter().all(|h| h.len() == 64));

    // Regenerar códigos exige la contraseña actual e invalida los anteriores.
    assert!(regenerate_recovery_codes(conn, &authority, "Incorrecta2026!").is_err());
    let fresh_codes = regenerate_recovery_codes(conn, &authority, "AutoridadFirma2026!").unwrap();
    assert_eq!(fresh_codes.len(), 5);
    assert!(recover_authority_with_code(conn, "autoridad", &recovery[0], "NuevaAutoridad2026!").is_err());

    // Recuperación con un código nuevo: cambio de contraseña y lote nuevo de códigos.
    let old_password = "AutoridadFirma2026!";
    let (recovered, new_codes) = recover_authority_with_code(conn, "autoridad", &fresh_codes[0], "Recuperada2026!").unwrap();
    assert_eq!(recovered.id, authority.id);
    assert_eq!(new_codes.len(), 5);
    assert_eq!(authenticate(conn, "autoridad", old_password).is_err(), true);
    let authority = authenticate(conn, "autoridad", "Recuperada2026!").unwrap();
    assert!(recover_authority_with_code(conn, "autoridad", &fresh_codes[1], "Otra2026!").is_err());

    // Solicitud de acto: promover subdirección (regla aflojada) con dos firmas por sesión.
    let req = create_director_request(
        conn,
        &authority,
        &AssignDirectorRequest {
            accion: "promover".into(),
            user_id: Some(subdir.id),
            username: None,
            nombre: None,
            common: AuthorityActCommon::default(),
        },
    )
    .unwrap();
    assert_eq!(req.status, "pendiente");
    assert_eq!(req.target_user_id, Some(subdir.id));
    assert_eq!(req.target_username.as_deref(), Some("subdir"));
    let pending_doc = list_pending_for_witness(conn, &docente).unwrap();
    assert!(pending_doc.iter().any(|r| r.id == req.id));
    let pending_sec = list_pending_for_witness(conn, &secretaria).unwrap();
    assert!(pending_sec.iter().any(|r| r.id == req.id));
    // La persona designada no puede firmar su propio acto.
    assert!(list_pending_for_witness(conn, &subdir).is_ok());
    assert!(!list_pending_for_witness(conn, &subdir).unwrap().iter().any(|r| r.id == req.id));
    assert!(list_pending_for_witness(conn, &authority).is_err());

    // Contraseña incorrecta, firma y firma duplicada.
    assert!(sign_request(conn, &docente, req.id, "Incorrecta2026!", true, "").is_err());
    let s1 = sign_request(conn, &docente, req.id, "DocenteFirma2026!", true, "").unwrap();
    assert_eq!(s1.status, "pendiente");
    assert_eq!(s1.firmas_restantes, 1);
    assert!(sign_request(conn, &docente, req.id, "DocenteFirma2026!", true, "").is_err());
    let s2 = sign_request(conn, &secretaria, req.id, "SecretariaFirma2026!", true, "").unwrap();
    assert_eq!(s2.status, REQUEST_STATUS_FIRMADA);
    assert_eq!(s2.firmas_restantes, 0);
    assert!(list_pending_for_witness(conn, &docente).unwrap().is_empty());

    let exec = execute_request(conn, dir.path(), &authority, req.id, &dek).unwrap();
    let res = match exec {
        SignRequestExecution::Director(r) => r,
        _ => panic!("se esperaba acto de dirección"),
    };
    assert_eq!(res.director_user_id, subdir.id);
    assert_eq!(active_directors(conn).unwrap(), 1);
    assert!(!get_user(conn, director.id).unwrap().activo);
    let now_sub = get_user(conn, subdir.id).unwrap();
    assert_eq!(now_sub.rol, "director");
    assert!(now_sub.activo);
    assert!(now_sub.must_change_password);
    assert_eq!(res.testigos[0].username, "docente");
    assert_eq!(res.testigos[1].username, "secretaria");
    let acts = list_authority_acts(conn).unwrap();
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].tipo, "asignar_director");
    assert_eq!(acts[0].witness1.as_ref().unwrap().username, "docente");
    assert!(acts[0].witness1.as_ref().unwrap().signed_at <= acts[0].witness2.as_ref().unwrap().signed_at);
    let mine = list_my_requests(conn, &authority).unwrap();
    assert_eq!(mine[0].id, req.id);
    assert_eq!(mine[0].status, REQUEST_STATUS_EJECUTADA);
    assert!(execute_request(conn, dir.path(), &authority, req.id, &dek).is_err());

    // Solicitud de alta de autoridad: un rechazo cierra la solicitud y se requiere una nueva.
    let auth_req = ManageAuthorityRequest {
        accion: "crear".into(),
        user_id: None,
        username: Some("autoridad2".into()),
        nombre: Some("Segunda Autoridad".into()),
        cargo: Some("Jefa de sector".into()),
        common: AuthorityActCommon::default(),
    };
    let r1 = create_authority_request(conn, &authority, &auth_req).unwrap();
    sign_request(conn, &docente, r1.id, "DocenteFirma2026!", true, "").unwrap();
    let rej = sign_request(conn, &secretaria, r1.id, "SecretariaFirma2026!", false, "No procede por ahora").unwrap();
    assert_eq!(rej.status, REQUEST_STATUS_RECHAZADA);
    let mine = list_my_requests(conn, &authority).unwrap();
    let r1_row = mine.iter().find(|r| r.id == r1.id).unwrap();
    assert_eq!(r1_row.status, REQUEST_STATUS_RECHAZADA);
    assert!(r1_row.error_message.contains("No procede"));
    assert!(execute_request(conn, dir.path(), &authority, r1.id, &dek).is_err());

    let r2 = create_authority_request(conn, &authority, &auth_req).unwrap();
    sign_request(conn, &docente, r2.id, "DocenteFirma2026!", true, "").unwrap();
    sign_request(conn, &secretaria, r2.id, "SecretariaFirma2026!", true, "").unwrap();
    let exec2 = execute_request(conn, dir.path(), &authority, r2.id, &dek).unwrap();
    let res2 = match exec2 {
        SignRequestExecution::Authority(r) => r,
        _ => panic!("se esperaba acto de autoridad"),
    };
    assert_eq!(res2.username, "autoridad2");
    let code2 = res2.activation_code.clone().unwrap();
    assert!(code2.starts_with("AMXA1."));
    assert!(activate_authority_with_recovery(conn, "autoridad2", &code2, "Autoridad2Firma2026!").is_ok());
    let authority2 = authenticate(conn, "autoridad2", "Autoridad2Firma2026!").unwrap();

    // Cancelación de solicitud pendiente y evidencia de solicitud.
    let r3 = create_authority_request(conn, &authority2, &auth_req).unwrap_or_else(|_| {
        // Si el usuario ya existe o hay límite, probamos con un cese de la primera autoridad.
        create_authority_request(
            conn,
            &authority,
            &ManageAuthorityRequest {
                accion: "cesar".into(),
                user_id: Some(authority2.id),
                username: None,
                nombre: None,
                cargo: None,
                common: AuthorityActCommon::default(),
            },
        )
        .unwrap()
    });
    cancel_request(conn, &authority, r3.id).unwrap();
    assert!(list_pending_for_witness(conn, &docente).unwrap().iter().all(|r| r.id != r3.id));

    // Evidencia en solicitud: visible para testigo elegible, sin exponerla al resto.
    let ev_req = create_authority_request(
        conn,
        &authority,
        &ManageAuthorityRequest {
            accion: "cesar".into(),
            user_id: Some(authority2.id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon {
                motivo: "Prueba de evidencia".into(),
                doc_ref: "OFICIO/FIRMA-1".into(),
                doc_resguardo: "Archivo".into(),
                evidence_base64: Some(png_data_url()),
                testigo1: None,
                testigo2: None,
            },
        },
    )
    .unwrap();
    assert!(ev_req.evidence_disponible);
    let ev = get_request_evidence(conn, &docente, ev_req.id).unwrap();
    assert_eq!(ev.mime, "image/jpeg");
    assert_eq!(ev.sha256, ev_req.evidence_sha256);
    assert!(get_request_evidence(conn, &authority, ev_req.id).is_ok());

    // Exportación abierta: sin evidencia, sin códigos de recuperación ni solicitudes.
    let exported = export_decrypted(conn, dir.path()).unwrap();
    let exp_path = dir.path().join("export-firma.sqlite");
    std::fs::write(&exp_path, &exported).unwrap();
    let plain = Connection::open(&exp_path).unwrap();
    for table in ["authority_recovery_codes", "authority_sign_requests", "authority_sign_signatures", "authority_act_documents", "authority_activations"] {
        let n: i64 = plain.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "la exportación abierta no debe contener {table}");
    }
}

#[test]
fn rescate_local_con_testigos_en_los_dos_supuestos() {
    let (dir, out) = setup_with(&[
        ("auth1", "Autoridad Uno", "Supervisora"),
        ("auth2", "Autoridad Dos", "Jefa de sector"),
    ]);
    let conn = &out.conn;
    let dek: Dek = out.dek.clone();
    let (director, docente, secretaria, _subdir) = prep_with_subdir(conn, dir.path(), &out);
    let auth1_id = get_user_by_username(conn, "auth1").unwrap().unwrap().id;
    let auth2_id = get_user_by_username(conn, "auth2").unwrap().unwrap().id;
    assert_eq!(count_activated_authorities(conn).unwrap(), 0);
    let outside = create_rescue_request(
        conn,
        &director,
        false,
        &ManageAuthorityRequest {
            accion: "rescate".into(),
            user_id: Some(auth1_id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon::default(),
        },
    );
    assert!(outside.is_err());

    // Supuesto 1: cero autoridades activadas, código perdido → rescate local con testigos.
    let rescue_req = create_rescue_request(
        conn,
        &director,
        true,
        &ManageAuthorityRequest {
            accion: "rescate".into(),
            user_id: Some(auth1_id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon { motivo: "Código extraviado".into(), ..Default::default() },
        },
    )
    .unwrap();
    assert_eq!(rescue_req.kind, "rescue");
    // Docente y secretaría firman desde su sesión; el director no puede firmar.
    assert!(sign_request(conn, &director, rescue_req.id, "DirectorFirma2026!", true, "").is_err());
    sign_request(conn, &docente, rescue_req.id, "DocenteFirma2026!", true, "").unwrap();
    sign_request(conn, &secretaria, rescue_req.id, "SecretariaFirma2026!", true, "").unwrap();
    let exec = execute_request(conn, dir.path(), &director, rescue_req.id, &dek).unwrap();
    let res = match exec {
        SignRequestExecution::Authority(r) => r,
        _ => panic!("se esperaba resultado de autoridad"),
    };
    let code1 = res.activation_code.clone().unwrap();
    assert!(code1.starts_with("AMXA1."));
    assert!(activate_authority_with_recovery(conn, "auth1", &code1, "AuthUnoFirma2026!").is_ok());
    assert_eq!(count_activated_authorities(conn).unwrap(), 1);
    assert!(authenticate(conn, "auth1", "AuthUnoFirma2026!").is_ok());

    // Supuesto 2: única autoridad activada sin contraseña → rescate solo de esa misma cuenta.
    let pending_target = create_rescue_request(
        conn,
        &director,
        true,
        &ManageAuthorityRequest {
            accion: "rescate".into(),
            user_id: Some(auth2_id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon::default(),
        },
    );
    assert!(pending_target.is_err(), "con una autoridad activada no se rescata una cuenta pendiente");
    let rescue_self = create_rescue_request(
        conn,
        &director,
        true,
        &ManageAuthorityRequest {
            accion: "rescate".into(),
            user_id: Some(auth1_id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon::default(),
        },
    )
    .unwrap();
    sign_request(conn, &docente, rescue_self.id, "DocenteFirma2026!", true, "").unwrap();
    sign_request(conn, &secretaria, rescue_self.id, "SecretariaFirma2026!", true, "").unwrap();
    let exec2 = execute_request(conn, dir.path(), &director, rescue_self.id, &dek).unwrap();
    let res2 = match exec2 {
        SignRequestExecution::Authority(r) => r,
        _ => panic!("se esperaba resultado de autoridad"),
    };
    // La contraseña anterior quedó invalidada y el código nuevo permite reactivar el acceso.
    assert!(activate_authority_with_recovery(conn, "auth1", &code1, "OtraClave2026!").is_err());
    let code_rescue = res2.activation_code.clone().unwrap();
    assert!(activate_authority_with_recovery(conn, "auth1", &code_rescue, "AuthUnoRescate2026!").is_ok());
    assert!(authenticate(conn, "auth1", "AuthUnoFirma2026!").is_err());
    assert!(authenticate(conn, "auth1", "AuthUnoRescate2026!").is_ok());

    // Si hay dos autoridades activadas, el rescate local queda bloqueado.
    let code2 = out.response.authorities_created.iter().find(|a| a.username == "auth2").unwrap().activation_code.clone();
    activate_authority_with_recovery(conn, "auth2", &code2, "AuthDosFirma2026!").unwrap();
    assert_eq!(count_activated_authorities(conn).unwrap(), 2);
    assert!(create_rescue_request(
        conn,
        &director,
        true,
        &ManageAuthorityRequest {
            accion: "rescate".into(),
            user_id: Some(auth1_id),
            username: None,
            nombre: None,
            cargo: None,
            common: AuthorityActCommon::default(),
        },
    )
    .is_err());

    let acts = list_authority_acts(conn).unwrap();
    assert!(acts.iter().any(|a| a.tipo == "rescate_autoridad"));
    assert!(acts.iter().all(|a| a.created_by_rol == "director"));
}
