// SPDX-License-Identifier: GPL-3.0-or-later
export type Rol = 'director' | 'subdirector' | 'docente' | 'secretaria' | 'autoridad';

export interface Period {
  numero: number;
  nombre: string;
  inicio: string;
  fin: string;
}

export interface SchoolConfig {
  nombre: string;
  cct: string;
  turno: string;
  entidad: string;
  municipio: string;
  direccion: string;
  telefono: string;
  responsable: string;
  tipo_plantel: 'preescolar' | 'primaria' | 'secundaria' | 'cam';
  cam_tipo: 'basico' | 'basico_fpt' | 'laboral' | null;
  modalidad: string;
  ciclo_escolar: string;
  fecha_inicio: string;
  fecha_fin: string;
  primaria_eval_mode: 'campos' | 'asignaturas';
  face_enabled: boolean;
  face_threshold: number;
  face_margin: number;
  backup_auto: boolean;
  backup_dir: string | null;
  backup_keep: number;
  alerta_asistencia: number;
  auto_lock_minutes: number;
}

export interface UserInfo {
  id: number;
  username: string;
  nombre: string;
  rol: Rol;
  activo: boolean;
  must_change_password: boolean;
  valid_from: string | null;
  valid_until: string | null;
  last_login: string | null;
  created_at: string;
}

export interface SessionInfo {
  user: UserInfo;
  school: SchoolConfig;
  periods: Period[];
  es_anfitrion: boolean;
  lan_url: string | null;
  version: string;
  master_expires_at: string | null;
}

export interface HealthInfo {
  ok: boolean;
  needs_setup: boolean;
  locked: boolean;
  local?: boolean;
  can_setup?: boolean;
  version: string;
  lan_url: string | null;
  tls_fingerprint: string | null;
}

export interface InitialCredential {
  username: string;
  nombre: string;
  rol: Rol;
  password: string;
  nota: string;
}

export interface AuthoritySetupInput {
  username: string;
  nombre: string;
  cargo: string;
}

export interface AuthorityInitialCredential {
  username: string;
  nombre: string;
  cargo: string;
  activation_code: string;
}

export interface SetupResponse {
  school: SchoolConfig;
  periods: Period[];
  credentials: InitialCredential[];
  authorities_created: AuthorityInitialCredential[];
  custody_import_code: string | null;
  custody_instructions: string[];
  vault_id: string;
}

export interface AuthorityStatus {
  hay_autoridades: boolean;
  total: number;
  activas: number;
  activadas: number;
  pendientes_activacion: number;
  testigos_activos: number;
  testigos_recomendados: number;
  puede_bootstrap: boolean;
  puede_rescatar: boolean;
}

export interface AuthorityStaffItem {
  id: number;
  username: string;
  nombre: string;
  rol: Rol;
  activo: boolean;
  cargo: string | null;
  pendiente_activacion: boolean;
  puede_testificar: boolean;
}

export interface SignRequestSignature {
  username: string;
  rol: string;
  decision: 'firmada' | 'rechazada';
  signed_at: string;
  reason: string;
}

export interface SignRequestSummary {
  id: number;
  kind: 'director' | 'authority' | 'rescue';
  action: string;
  status: 'pendiente' | 'firmada' | 'ejecutando' | 'ejecutada' | 'rechazada' | 'cancelada' | 'expirada';
  actor_username: string;
  actor_rol: string;
  target_user_id: number | null;
  target_username: string | null;
  target_nombre: string;
  motivo: string;
  doc_ref: string;
  doc_resguardo: string;
  evidence_disponible: boolean;
  evidence_sha256: string;
  created_at: string;
  expires_at: string;
  firmas: SignRequestSignature[];
  error_message: string;
}

export interface SignRequestSignOutcome {
  ok: boolean;
  status: SignRequestSummary['status'];
  mensaje: string;
  firmas_restantes: number;
}

export type SignRequestExecution =
  | { kind: 'director'; result: DirectorAssignmentResult }
  | { kind: 'authority'; result: AuthorityManagementResult };

export interface RescueCandidates {
  autoridades_activadas: number;
  puede_crear: boolean;
  autoridades: AuthorityStaffItem[];
}

export interface WitnessCredentials {
  username: string;
  password: string;
}

export interface WitnessSummary {
  user_id: number | null;
  username: string;
  rol: string;
  signed_at: string;
}

export interface DirectorAssignmentResult {
  ok: boolean;
  act_id: number;
  message: string;
  director_user_id: number;
  director_username: string;
  director_nombre: string;
  temporary_password: string;
  inhabilitados: { id: number; username: string }[];
  testigos: WitnessSummary[];
  evidence_sha256: string;
}

export interface AuthorityManagementResult {
  ok: boolean;
  act_id: number;
  user_id: number;
  username: string;
  activation_code: string | null;
  message: string;
  testigos: WitnessSummary[];
  evidence_sha256: string;
}

export interface AuthorityAct {
  id: number;
  tipo: string;
  created_at: string;
  executed_at: string;
  created_by_username: string;
  created_by_rol: string;
  target_user_id: number | null;
  target_username: string | null;
  target_nombre: string;
  detalle: Record<string, unknown>;
  motivo: string;
  doc_ref: string;
  doc_resguardo: string;
  witness1: WitnessSummary | null;
  witness2: WitnessSummary | null;
  result: Record<string, unknown>;
  evidence_sha256: string;
  evidence_disponible: boolean;
}

export interface AuthorityEvidence {
  id: number;
  mime: string;
  sha256: string;
  base64: string;
}

export interface Classroom {
  id: number;
  nombre: string;
  nivel: string;
  grado: number;
  fase: number;
  eval_mode: 'cualitativa' | 'numerico_campos' | 'numerico_asignaturas';
  teacher_id: number | null;
  teacher_name: string | null;
  activo: boolean;
  capacidad: number;
  ciclo_escolar: string;
  talleres: string[];
  students_count: number;
  created_at: string;
  coverage_id: number | null;
  coverage_substitute_id: number | null;
  coverage_substitute_name: string | null;
  coverage_start: string | null;
  coverage_end: string | null;
}

export interface CoverageRow {
  id: number;
  classroom_id: number;
  official_teacher_id: number | null;
  official_teacher_name: string | null;
  substitute_user_id: number;
  substitute_username: string;
  substitute_nombre: string;
  substitute_rol: Rol;
  start_date: string;
  end_date: string | null;
  motivo: string;
  created_by_username: string;
  created_at: string;
  ended_at: string | null;
  ended_by_username: string | null;
  end_reason: string;
  converted_permanent: boolean;
  estado: 'activa' | 'programada' | 'vencida' | 'finalizada' | 'convertida';
}

export interface ClassroomInput {
  nombre: string;
  nivel: string;
  grado: number;
  teacher_id: number | null;
  eval_mode?: string | null;
  talleres: string[];
  capacidad?: number | null;
  activo?: boolean | null;
}

export interface RestoreApplyResponse {
  ok: boolean;
  mensaje: string;
}

export interface Item {
  id: number;
  classroom_id: number;
  clave: string;
  nombre: string;
  campo: string;
  tipo: 'campo' | 'disciplina' | 'taller';
  orden: number;
  acreditable: boolean;
  activo: boolean;
}

export interface Pca {
  student_id: number;
  ciclo_escolar: string;
  diagnostico: string;
  apoyos: string;
  ajustes: string;
  metas: string;
  updated_at?: string | null;
}

export interface Student {
  id: number;
  nombres: string;
  apellidos: string;
  nombre_completo: string;
  curp: string | null;
  fecha_nacimiento: string | null;
  sexo: string | null;
  tutor_nombre: string;
  tutor_telefono: string;
  tutor_email: string;
  direccion: string;
  notas: string;
  discapacidad: string;
  consentimiento_biometrico: boolean;
  activo: boolean;
  classroom_id: number | null;
  enrollment_id: number | null;
  enrolled_at: string | null;
  face_count: number;
  created_at: string;
  pca?: Pca | null;
}

export interface StudentInput {
  nombres: string;
  apellidos: string;
  curp: string | null;
  fecha_nacimiento: string | null;
  sexo: string | null;
  tutor_nombre: string;
  tutor_telefono: string;
  tutor_email: string;
  direccion: string;
  notas: string;
  discapacidad: string;
  consentimiento_biometrico: boolean;
}

export type EstadoAsistencia = 'pendiente' | 'presente' | 'ausente' | 'retardo' | 'justificado';

export interface AttendanceRecord {
  student_id: number;
  nombre: string;
  estado: EstadoAsistencia;
  observacion: string;
  metodo: 'manual' | 'facial';
  registrado_en: string | null;
}

export interface AttendanceSummary {
  presentes: number;
  ausentes: number;
  retardos: number;
  justificados: number;
  pendientes: number;
  total: number;
}

export interface AttendanceSession {
  classroom_id: number;
  classroom_nombre: string;
  fecha: string;
  existe: boolean;
  estado: 'abierta' | 'cerrada';
  metodo: 'manual' | 'facial' | 'mixto';
  cerrada_en: string | null;
  registros: AttendanceRecord[];
  resumen: AttendanceSummary;
}

export interface AttendanceHistoryRow {
  fecha: string;
  estado: string;
  metodo: string;
  resumen: AttendanceSummary;
}

export interface GradeCell {
  item_id: number;
  calificacion: number | null;
  nivel: NivelLogro | null;
  observacion: string;
}

export interface StudentGrades {
  student: Student;
  celdas: GradeCell[];
}

export interface GradesResponse {
  classroom: Classroom;
  items: Item[];
  periodos: Period[];
  estudiantes: StudentGrades[];
  limites: { min: number; max: number } | null;
  es_cualitativo: boolean;
}

export type NivelLogro = 'requiere_apoyo' | 'en_proceso' | 'logrado' | 'destacado';

export interface FaceEnrollResponse {
  ok: boolean;
  mensaje: string;
  templates: number;
  calidad: number;
}

export interface FaceMatch {
  student_id: number;
  nombre: string;
  similitud: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface FaceRecognizeResponse {
  caras_detectadas: number;
  coincidencias: FaceMatch[];
  coincidencias_ambiguas: number;
  umbral: number;
  ms: number;
}

export interface FaceStatus {
  disponible: boolean;
  mensaje: string;
  modelos_dir: string;
}

export interface GroupFieldCell {
  campo: string;
  corto: string;
  valor: number | null;
  texto: string;
  tono: 'bien' | 'medio' | 'riesgo' | 'sin_datos';
  detalle: string;
}

export interface GroupMatrixRow {
  classroom_id: number;
  nombre: string;
  nivel: string;
  nivel_nombre: string;
  eval_mode: string;
  students_count: number;
  asistencia_pct: number | null;
  celdas: GroupFieldCell[];
  alertas: number;
}

export interface DashboardData {
  periodo: number;
  periodo_nombre: string;
  unidad: 'promedio' | 'porcentaje' | 'mixto';
  kpis: {
    grupos_total: number;
    grupos_listos: number;
    captura_calificaciones_pct: number;
    sesiones_hoy: number;
    grupos_con_asistencia_hoy: number;
    alertas: number;
    reportes_periodo: number;
  };
  grupos: GroupMatrixRow[];
  campos: { clave: string; nombre: string; corto: string; color: string }[];
  tendencia: { campo: string; nombre: string; puntos: (number | null)[] }[];
  asistencia_semanal: { etiqueta: string; porcentaje: number | null }[];
  alertas: {
    tipo: string;
    severidad: string;
    titulo: string;
    detalle: string;
    classroom_id: number | null;
    student_id: number | null;
  }[];
  areas_oportunidad: {
    classroom_id: number;
    classroom_nombre: string;
    item_nombre: string;
    campo: string;
    valor: number;
    unidad: string;
  }[];
  a_quien_falta: {
    student_id: number;
    classroom_id: number;
    classroom_nombre: string;
    nombre: string;
    motivo: string;
    valor: string;
    detalle: string;
  }[];
}

export interface DistributionSlice {
  etiqueta: string;
  cantidad: number;
  color: string;
}

export interface ItemAnalytics {
  item_id: number;
  clave: string;
  nombre: string;
  campo: string;
  tipo: string;
  acreditable: boolean;
  es_numerico: boolean;
  promedio: number | null;
  pct_logro: number | null;
  distribucion: DistributionSlice[];
}

export interface StudentPerformance {
  student_id: number;
  nombre: string;
  promedio: number | null;
  pct_logro: number | null;
  asistencia_pct: number | null;
  en_riesgo: boolean;
  motivos: string[];
}

export interface ClassroomAnalytics {
  classroom: Classroom;
  periodo: number;
  periodo_nombre: string;
  students_count: number;
  asistencia_pct: number | null;
  items: ItemAnalytics[];
  estudiantes: StudentPerformance[];
}

export interface StudentPeriodGrades {
  periodo: number;
  celdas: GradeCell[];
  promedio: number | null;
  pct_logro: number | null;
}

export interface StudentCard {
  student: Student;
  classroom: Classroom;
  items: Item[];
  es_cualitativo: boolean;
  limites: [number, number] | null;
  periodos: StudentPeriodGrades[];
  asistencia: { presentes: number; ausentes: number; retardos: number; justificados: number; total: number; pct: number | null };
  pca: Pca | null;
}

export interface BackupInfo {
  filename: string;
  created_at: string;
  label: string;
  size_bytes: number;
  school: string;
  ciclo_escolar: string;
  db_size: number;
  sha256: string;
}

export interface CustodyStatus {
  configurada: boolean;
  key_id: string | null;
  enrolled_at: string | null;
  vault_id: string;
}

export interface AuditRow {
  id: number;
  ts: string;
  username: string;
  rol: string;
  accion: string;
  entidad: string | null;
  entidad_id: string | null;
  detalle: string;
}

export interface ReportHistoryRow {
  id: number;
  ts: string;
  username: string;
  accion: string;
  detalle: string;
}

export interface RestoreInspectResponse {
  pending_id: string;
  backup: BackupInfo;
  has_custodian_recovery: boolean;
  same_vault: boolean;
  can_restore_same_vault: boolean;
  mensaje: string;
}

export interface MasterChallengeResponse {
  pending_id: string;
  challenge_code: string;
  expires_at: string;
  instructions: string;
  custodian_key_id: string;
}

export interface MasterGrantResponse {
  ok: boolean;
  expires_at: string;
  bucket_date: string;
  mensaje: string;
}

export interface RestoreSummary {
  school: string;
  cct: string;
  ciclo_escolar: string;
  created_at: string;
  label: string;
  users: number;
  students: number;
  classrooms: number;
  grades: number;
  schema_version: number;
}

export interface CatalogData {
  tipos_plantel: { id: string; nombre: string; descripcion: string }[];
  cam_tipos: { id: string; nombre: string; descripcion: string }[];
  modalidades: { id: string; nombre: string }[];
  turnos: { id: string; nombre: string }[];
  niveles: { id: string; nombre: string; grados: number[]; fases: number[] }[];
  niveles_por_tipo: Record<string, string[]>;
  grados_por_nivel: Record<string, number[]>;
  campos: { clave: string; nombre: string; corto: string; color: string }[];
  niveles_logro: { id: string; nombre: string }[];
  estados_asistencia: { id: string; nombre: string }[];
  reglas: Record<string, string>;
}

// ---------------------------------------------------------------------------
// Cierre de ciclo y archivo escolar
// ---------------------------------------------------------------------------

export type DestinoCierre = 'promover' | 'repetir' | 'egresar';

export interface NextStep {
  nivel: string;
  grado: number;
  label: string;
}

export interface NewCycleInfo {
  ciclo_escolar: string;
  fecha_inicio: string;
  fecha_fin: string;
  periods: Period[];
}

export interface CloseStudentPreview {
  id: number;
  nombre_completo: string;
  curp: string | null;
}

export interface CloseClassroomPreview {
  id: number;
  nombre: string;
  nivel: string;
  grado: number;
  eval_mode: string;
  teacher_id: number | null;
  teacher_name: string | null;
  next: NextStep | null;
  default_destino: DestinoCierre;
  allowed_destinos: DestinoCierre[];
  students: CloseStudentPreview[];
}

export interface ClosePreview {
  current_cycle: string;
  tipo_plantel: string;
  cam_tipo: string | null;
  next_cycle: NewCycleInfo;
  classrooms: CloseClassroomPreview[];
  total_students: number;
  total_to_archive_by_default: number;
}

export interface CloseStudentDecision {
  student_id: number;
  classroom_id: number;
  destino: DestinoCierre;
  motivo?: string | null;
}

export interface CloseCycleRequest {
  new_cycle: NewCycleInfo;
  decisiones: CloseStudentDecision[];
}

export interface ArchiveInfo {
  id: number;
  archive_uid: string;
  ciclo_escolar: string;
  label: string;
  filename: string;
  created_at: string;
  students_count: number;
  classrooms_count: number;
  size_bytes: number;
  sha256: string;
  disponible: boolean;
}

export interface CloseCycleResponse {
  ok: boolean;
  previous_cycle: string;
  new_cycle: string;
  promoted: number;
  repeating: number;
  archived: number;
  new_classrooms: number;
  archive: ArchiveInfo | null;
  backup_filename: string;
  mensaje: string;
}

export interface ArchiveStudentSummary {
  id: number;
  nombre_completo: string;
  curp: string | null;
  ciclo_escolar: string;
  nivel: string;
  grado: number;
  classroom_nombre: string;
  motivo: string;
  fecha_egreso: string;
}

export interface ArchiveStudent {
  id: number;
  nombres: string;
  apellidos: string;
  nombre_completo: string;
  curp: string | null;
  fecha_nacimiento: string | null;
  sexo: string | null;
  tutor_nombre: string;
  tutor_telefono: string;
  tutor_email: string;
  direccion: string;
  notas: string;
  discapacidad: string;
  classroom_nombre: string;
  nivel: string;
  grado: number;
  teacher_name: string | null;
  ciclo_escolar: string;
  motivo: string;
  fecha_egreso: string;
}

export interface ArchiveGradeRow {
  item_id: number;
  item_nombre: string;
  campo: string;
  tipo: string;
  acreditable: boolean;
  periodo: number;
  calificacion: number | null;
  nivel: NivelLogro | null;
  observacion: string;
}

export interface ArchiveAttendanceRow {
  fecha: string;
  estado: string;
  observacion: string;
  metodo: string;
}

export interface ArchiveStudentDetail {
  student: ArchiveStudent;
  school_name: string;
  cct: string;
  ciclo_escolar: string;
  periods: Period[];
  grades: ArchiveGradeRow[];
  attendance: ArchiveAttendanceRow[];
  attendance_summary: AttendanceSummary;
  pca: Pca | null;
}
