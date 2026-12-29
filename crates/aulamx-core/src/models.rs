// SPDX-License-Identifier: GPL-3.0-or-later
use serde::{Deserialize, Serialize};

fn default_primaria_mode() -> String {
    "campos".into()
}
fn default_face_threshold() -> f64 {
    0.42
}
fn default_face_margin() -> f64 {
    0.08
}
fn default_auto_lock_minutes() -> i64 {
    15
}
fn default_keep() -> i64 {
    30
}
fn default_alerta() -> f64 {
    80.0
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Period {
    pub numero: i64,
    pub nombre: String,
    pub inicio: String,
    pub fin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchoolConfig {
    pub nombre: String,
    pub cct: String,
    pub turno: String,
    pub entidad: String,
    pub municipio: String,
    #[serde(default)]
    pub direccion: String,
    #[serde(default)]
    pub telefono: String,
    #[serde(default)]
    pub responsable: String,
    /// `preescolar`, `primaria`, `secundaria` o `cam`.
    pub tipo_plantel: String,
    /// `basico`, `basico_fpt` o `laboral` (solo CAM).
    #[serde(default)]
    pub cam_tipo: Option<String>,
    /// `escolarizado`, `no_escolarizado` o `mixto`.
    pub modalidad: String,
    pub ciclo_escolar: String,
    pub fecha_inicio: String,
    pub fecha_fin: String,
    #[serde(default = "default_primaria_mode")]
    pub primaria_eval_mode: String,
    #[serde(default = "default_true")]
    pub face_enabled: bool,
    #[serde(default = "default_face_threshold")]
    pub face_threshold: f64,
    /// Margen mínimo entre la mejor y la segunda mejor coincidencia facial.
    #[serde(default = "default_face_margin")]
    pub face_margin: f64,
    #[serde(default = "default_true")]
    pub backup_auto: bool,
    #[serde(default)]
    pub backup_dir: Option<String>,
    #[serde(default = "default_keep")]
    pub backup_keep: i64,
    #[serde(default = "default_alerta")]
    pub alerta_asistencia: f64,
    /// Minutos de inactividad antes de bloquear la base automáticamente (0 = desactivado).
    #[serde(default = "default_auto_lock_minutes")]
    pub auto_lock_minutes: i64,
}

impl SchoolConfig {
    pub fn nivel_regular(&self) -> &str {
        &self.tipo_plantel
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub nombre: String,
    pub rol: String,
    pub activo: bool,
    pub must_change_password: bool,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    pub last_login: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitialCredential {
    pub username: String,
    pub nombre: String,
    pub rol: String,
    pub password: String,
    pub nota: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthoritySetupInput {
    pub username: String,
    pub nombre: String,
    #[serde(default)]
    pub cargo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityInitialCredential {
    pub username: String,
    pub nombre: String,
    pub cargo: String,
    pub activation_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupRequest {
    pub school: SchoolConfig,
    pub periods: Vec<Period>,
    #[serde(default)]
    pub custodian_enrollment_code: Option<String>,
    #[serde(default)]
    pub authorities: Vec<AuthoritySetupInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupResponse {
    pub school: SchoolConfig,
    pub periods: Vec<Period>,
    pub credentials: Vec<InitialCredential>,
    #[serde(default)]
    pub authorities_created: Vec<AuthorityInitialCredential>,
    pub custody_import_code: Option<String>,
    pub custody_instructions: Vec<String>,
    pub vault_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub user: UserInfo,
    pub school: SchoolConfig,
    pub periods: Vec<Period>,
    pub es_anfitrion: bool,
    pub lan_url: Option<String>,
    pub version: String,
    pub master_expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub nombre: String,
    pub rol: String,
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub valid_until: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub nombre: String,
    pub rol: String,
    pub activo: bool,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserCreatedResponse {
    pub user: UserInfo,
    pub temporary_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Classroom {
    pub id: i64,
    pub nombre: String,
    pub nivel: String,
    pub grado: i64,
    pub fase: i64,
    pub eval_mode: String,
    pub teacher_id: Option<i64>,
    pub teacher_name: Option<String>,
    pub activo: bool,
    pub capacidad: i64,
    pub ciclo_escolar: String,
    pub talleres: Vec<String>,
    pub students_count: i64,
    pub created_at: String,
    /// Cobertura temporal activa para el día de hoy (si existe).
    pub coverage_id: Option<i64>,
    pub coverage_substitute_id: Option<i64>,
    pub coverage_substitute_name: Option<String>,
    pub coverage_start: Option<String>,
    pub coverage_end: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassroomInput {
    pub nombre: String,
    pub nivel: String,
    pub grado: i64,
    pub teacher_id: Option<i64>,
    #[serde(default)]
    pub eval_mode: Option<String>,
    #[serde(default)]
    pub talleres: Vec<String>,
    #[serde(default)]
    pub capacidad: Option<i64>,
    #[serde(default)]
    pub activo: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub classroom_id: i64,
    pub clave: String,
    pub nombre: String,
    pub campo: String,
    pub tipo: String,
    pub orden: i64,
    pub acreditable: bool,
    pub activo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StudentInput {
    pub nombres: String,
    pub apellidos: String,
    #[serde(default)]
    pub curp: Option<String>,
    #[serde(default)]
    pub fecha_nacimiento: Option<String>,
    #[serde(default)]
    pub sexo: Option<String>,
    #[serde(default)]
    pub tutor_nombre: String,
    #[serde(default)]
    pub tutor_telefono: String,
    #[serde(default)]
    pub tutor_email: String,
    #[serde(default)]
    pub direccion: String,
    #[serde(default)]
    pub notas: String,
    /// Condición, diagnóstico o barrera descrita por el personal (especialmente CAM).
    #[serde(default)]
    pub discapacidad: String,
    #[serde(default)]
    pub consentimiento_biometrico: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Student {
    pub id: i64,
    pub nombres: String,
    pub apellidos: String,
    pub nombre_completo: String,
    pub curp: Option<String>,
    pub fecha_nacimiento: Option<String>,
    pub sexo: Option<String>,
    pub tutor_nombre: String,
    pub tutor_telefono: String,
    pub tutor_email: String,
    pub direccion: String,
    pub notas: String,
    pub discapacidad: String,
    pub consentimiento_biometrico: bool,
    pub activo: bool,
    pub classroom_id: Option<i64>,
    pub enrollment_id: Option<i64>,
    pub enrolled_at: Option<String>,
    pub face_count: i64,
    pub created_at: String,
    #[serde(default)]
    pub pca: Option<Pca>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Pca {
    #[serde(default)]
    pub student_id: i64,
    #[serde(default)]
    pub ciclo_escolar: String,
    pub diagnostico: String,
    pub apoyos: String,
    pub ajustes: String,
    pub metas: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BajaRequest {
    pub motivo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AttendanceRecordInput {
    pub student_id: i64,
    pub estado: String,
    #[serde(default)]
    pub observacion: String,
    #[serde(default)]
    pub metodo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceSaveRequest {
    pub fecha: String,
    pub registros: Vec<AttendanceRecordInput>,
    #[serde(default)]
    pub cerrar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceRecord {
    pub student_id: i64,
    pub nombre: String,
    pub estado: String,
    pub observacion: String,
    pub metodo: String,
    pub registrado_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AttendanceSummary {
    pub presentes: i64,
    pub ausentes: i64,
    pub retardos: i64,
    pub justificados: i64,
    pub pendientes: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceSession {
    pub classroom_id: i64,
    pub classroom_nombre: String,
    pub fecha: String,
    pub existe: bool,
    pub estado: String,
    pub metodo: String,
    pub cerrada_en: Option<String>,
    pub registros: Vec<AttendanceRecord>,
    pub resumen: AttendanceSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceHistoryRow {
    pub fecha: String,
    pub estado: String,
    pub metodo: String,
    pub resumen: AttendanceSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeCell {
    pub item_id: i64,
    pub calificacion: Option<i64>,
    pub nivel: Option<String>,
    pub observacion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentGrades {
    pub student: Student,
    pub celdas: Vec<GradeCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradesResponse {
    pub classroom: Classroom,
    pub items: Vec<Item>,
    pub periodos: Vec<Period>,
    pub estudiantes: Vec<StudentGrades>,
    pub limites: Option<GradeLimits>,
    pub es_cualitativo: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GradeLimits {
    pub min: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeRowInput {
    pub student_id: i64,
    pub item_id: i64,
    #[serde(default)]
    pub calificacion: Option<i64>,
    #[serde(default)]
    pub nivel: Option<String>,
    #[serde(default)]
    pub observacion: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradesSaveRequest {
    pub periodo: i64,
    pub filas: Vec<GradeRowInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceImageRequest {
    pub imagen_base64: String,
    #[serde(default)]
    pub umbral: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceEnrollResponse {
    pub ok: bool,
    pub mensaje: String,
    pub templates: i64,
    pub calidad: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceMatch {
    pub student_id: i64,
    pub nombre: String,
    pub similitud: f64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceRecognizeResponse {
    pub caras_detectadas: i64,
    pub coincidencias: Vec<FaceMatch>,
    /// Rostros que superaron el umbral pero quedaron demasiado cerca entre dos
    /// alumnos distintos (margen insuficiente); no se proponen.
    #[serde(default)]
    pub coincidencias_ambiguas: i64,
    pub umbral: f64,
    pub ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceStatus {
    pub disponible: bool,
    pub mensaje: String,
    pub modelos_dir: String,
}

// ---------------------------------------------------------------------------
// Analítica y tablero
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupFieldCell {
    pub campo: String,
    pub corto: String,
    pub valor: Option<f64>,
    pub texto: String,
    pub tono: String,
    pub detalle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMatrixRow {
    pub classroom_id: i64,
    pub nombre: String,
    pub nivel: String,
    pub nivel_nombre: String,
    pub eval_mode: String,
    pub students_count: i64,
    pub asistencia_pct: Option<f64>,
    pub celdas: Vec<GroupFieldCell>,
    pub alertas: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardKpis {
    pub grupos_total: i64,
    pub grupos_listos: i64,
    pub captura_calificaciones_pct: f64,
    pub sesiones_hoy: i64,
    pub grupos_con_asistencia_hoy: i64,
    pub alertas: i64,
    pub reportes_periodo: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldHeader {
    pub clave: String,
    pub nombre: String,
    pub corto: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldTrend {
    pub campo: String,
    pub nombre: String,
    pub puntos: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekAttendance {
    pub etiqueta: String,
    pub porcentaje: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertItem {
    pub tipo: String,
    pub severidad: String,
    pub titulo: String,
    pub detalle: String,
    pub classroom_id: Option<i64>,
    pub student_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Opportunity {
    pub classroom_id: i64,
    pub classroom_nombre: String,
    pub item_nombre: String,
    pub campo: String,
    pub valor: f64,
    pub unidad: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentAlert {
    pub student_id: i64,
    pub classroom_id: i64,
    pub classroom_nombre: String,
    pub nombre: String,
    pub motivo: String,
    pub valor: String,
    pub detalle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardData {
    pub periodo: i64,
    pub periodo_nombre: String,
    pub unidad: String,
    pub kpis: DashboardKpis,
    pub grupos: Vec<GroupMatrixRow>,
    pub campos: Vec<FieldHeader>,
    pub tendencia: Vec<FieldTrend>,
    pub asistencia_semanal: Vec<WeekAttendance>,
    pub alertas: Vec<AlertItem>,
    pub areas_oportunidad: Vec<Opportunity>,
    pub a_quien_falta: Vec<StudentAlert>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistributionSlice {
    pub etiqueta: String,
    pub cantidad: i64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemAnalytics {
    pub item_id: i64,
    pub clave: String,
    pub nombre: String,
    pub campo: String,
    pub tipo: String,
    pub acreditable: bool,
    pub es_numerico: bool,
    pub promedio: Option<f64>,
    pub pct_logro: Option<f64>,
    pub distribucion: Vec<DistributionSlice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentPerformance {
    pub student_id: i64,
    pub nombre: String,
    pub promedio: Option<f64>,
    pub pct_logro: Option<f64>,
    pub asistencia_pct: Option<f64>,
    pub en_riesgo: bool,
    pub motivos: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassroomAnalytics {
    pub classroom: Classroom,
    pub periodo: i64,
    pub periodo_nombre: String,
    pub students_count: i64,
    pub asistencia_pct: Option<f64>,
    pub items: Vec<ItemAnalytics>,
    pub estudiantes: Vec<StudentPerformance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRequest {
    pub classroom_id: i64,
    #[serde(default)]
    pub periodo: Option<i64>,
    #[serde(default)]
    pub student_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub desde: Option<String>,
    #[serde(default)]
    pub hasta: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportFile {
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportHistoryRow {
    pub id: i64,
    pub ts: String,
    pub username: String,
    pub accion: String,
    pub detalle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRow {
    pub id: i64,
    pub ts: String,
    pub username: String,
    pub rol: String,
    pub accion: String,
    pub entidad: Option<String>,
    pub entidad_id: Option<String>,
    pub detalle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub filename: String,
    pub created_at: String,
    pub label: String,
    pub size_bytes: u64,
    pub school: String,
    pub ciclo_escolar: String,
    pub db_size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupCreateResponse {
    pub backup: BackupInfo,
    pub mensaje: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreInspectResponse {
    pub pending_id: String,
    pub backup: BackupInfo,
    pub has_custodian_recovery: bool,
    pub same_vault: bool,
    pub can_restore_same_vault: bool,
    pub mensaje: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterChallengeResponse {
    pub pending_id: String,
    pub challenge_code: String,
    pub expires_at: String,
    pub instructions: String,
    pub custodian_key_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterVerifyRequest {
    pub pending_id: String,
    pub response_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterGrantResponse {
    pub ok: bool,
    pub expires_at: String,
    pub bucket_date: String,
    pub mensaje: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreApplyResponse {
    pub ok: bool,
    pub mensaje: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustodyStatus {
    pub configurada: bool,
    pub key_id: Option<String>,
    pub enrolled_at: Option<String>,
    pub vault_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollCustodyRequest {
    pub enrollment_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrollCustodyResponse {
    pub import_code: String,
    pub instructions: Vec<String>,
}
