// SPDX-License-Identifier: GPL-3.0-or-later
import type { Classroom, NivelLogro, Rol, SchoolConfig } from './types';

export const ROL_LABEL: Record<Rol, string> = {
  director: 'Director(a)',
  subdirector: 'Subdirector(a)',
  docente: 'Docente',
  secretaria: 'Secretaría',
  autoridad: 'Autoridad escolar',
};

export const ACT_TIPO_LABEL: Record<string, string> = {
  asignar_director: 'Asignación de director(a)',
  restituir_director: 'Restitución de director(a)',
  entrega_director: 'Entrega voluntaria de dirección',
  alta_autoridad: 'Alta de autoridad',
  cese_autoridad: 'Cese de autoridad',
  reactivar_autoridad: 'Reactivación de autoridad',
  codigo_autoridad: 'Regeneración de código de activación',
  rescate_autoridad: 'Rescate local de autoridad',
};

export const NIVELES: { id: NivelLogro; label: string; corto: string; color: string }[] = [
  { id: 'requiere_apoyo', label: 'Requiere apoyo', corto: 'RA', color: '#d9534f' },
  { id: 'en_proceso', label: 'En proceso', corto: 'EP', color: '#e0a23a' },
  { id: 'logrado', label: 'Logrado', corto: 'L', color: '#2f9e7a' },
  { id: 'destacado', label: 'Destacado', corto: 'D', color: '#3b82c4' },
];

export function nivelLogroLabel(nivel: string | null | undefined): string {
  return NIVELES.find((n) => n.id === nivel)?.label ?? '—';
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return '?';
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

export function avatarColor(seed: string): { bg: string; fg: string } {
  const palette = [
    ['#e8f1ff', '#2f5fa8'],
    ['#e6f4ec', '#1f7a55'],
    ['#fff1d9', '#9a5b13'],
    ['#f1e9ff', '#6741a8'],
    ['#ffe9e6', '#a13a30'],
    ['#e2f5f5', '#1c6e72'],
    ['#fdebf4', '#9c3a6b'],
    ['#edf0e4', '#59661f'],
  ];
  let h = 0;
  for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  const [bg, fg] = palette[h % palette.length];
  return { bg, fg };
}

export function fmtDate(iso: string | null | undefined, opts: Intl.DateTimeFormatOptions = { day: '2-digit', month: 'short', year: 'numeric' }): string {
  if (!iso) return '—';
  const d = new Date(iso.length <= 10 ? iso + 'T12:00:00' : iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString('es-MX', opts);
}

export function fmtDateTime(iso: string | null | undefined): string {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString('es-MX', { day: '2-digit', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
}

export function classroomDisplayName(c: Classroom, viewerId?: number): string {
  if (!c.coverage_id) return c.nombre;
  if (viewerId && c.coverage_substitute_id === viewerId) {
    const until = c.coverage_end ? ` hasta ${fmtDate(c.coverage_end)}` : ' hasta nuevo aviso';
    return `${c.nombre} · Cobertura temporal${until}`;
  }
  const who = c.coverage_substitute_name ? ` por ${c.coverage_substitute_name}` : '';
  const until = c.coverage_end ? ` hasta ${fmtDate(c.coverage_end)}` : '';
  return `${c.nombre} · Cobertura${who}${until}`;
}

export function coverageEstadoLabel(estado: string): string {
  switch (estado) {
    case 'activa': return 'Activa';
    case 'programada': return 'Programada';
    case 'vencida': return 'Vencida';
    case 'finalizada': return 'Finalizada';
    case 'convertida': return 'Convertida en permanente';
    default: return estado;
  }
}

export function todayISO(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function addDaysISO(iso: string, days: number): string {
  const d = new Date(iso + 'T12:00:00');
  d.setDate(d.getDate() + days);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

export function isoToInput(iso: string | null | undefined): string {
  if (!iso) return '';
  return iso.slice(0, 10);
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

export function gradoLabel(grado: number, nivel: string): string {
  if (grado <= 0) return nivel === 'formacion_trabajo' ? 'Formación para el Trabajo' : 'Inicial';
  return `${grado}°`;
}

export function nivelNombre(nivel: string): string {
  switch (nivel) {
    case 'inicial':
      return 'Educación Inicial';
    case 'preescolar':
      return 'Preescolar';
    case 'primaria':
      return 'Primaria';
    case 'secundaria':
      return 'Secundaria';
    case 'formacion_trabajo':
      return 'Formación para la Vida y el Trabajo';
    case 'cam':
      return 'CAM';
    default:
      return nivel;
  }
}

export function tipoPlantelLabel(tipo: string, camTipo: string | null): string {
  if (tipo === 'cam') {
    switch (camTipo) {
      case 'basico':
        return 'CAM Básico';
      case 'basico_fpt':
        return 'CAM Básico con Formación para el Trabajo';
      case 'laboral':
        return 'CAM Laboral';
      default:
        return 'Centro de Atención Múltiple';
    }
  }
  return nivelNombre(tipo);
}

export function evalModeLabel(mode: string): string {
  switch (mode) {
    case 'cualitativa':
      return 'Cualitativa (campos y talleres)';
    case 'numerico_campos':
      return 'Numérica por campos formativos';
    case 'numerico_asignaturas':
      return 'Numérica por disciplinas';
    default:
      return mode;
  }
}

export function campoNombre(campo: string): string {
  switch (campo) {
    case 'lenguajes':
      return 'Lenguajes';
    case 'saberes':
      return 'Saberes y Pensamiento Científico';
    case 'etica':
      return 'Ética, Naturaleza y Sociedades';
    case 'humano':
      return 'De lo Humano y lo Comunitario';
    case 'taller':
      return 'Formación para la Vida y el Trabajo';
    default:
      return campo;
  }
}

export function currentPeriodo(periods: { numero: number; inicio: string; fin: string }[]): number {
  const today = todayISO();
  for (const p of periods) {
    if (today >= p.inicio.slice(0, 10) && today <= p.fin.slice(0, 10)) return p.numero;
  }
  if (periods.length && today < periods[0].inicio.slice(0, 10)) return periods[0].numero;
  return periods.length ? periods[periods.length - 1].numero : 1;
}

export function evaluacionResumen(school: SchoolConfig): string {
  switch (school.tipo_plantel) {
    case 'preescolar':
      return 'Preescolar: evaluación cualitativa por campos formativos, sin números.';
    case 'primaria':
      return school.primaria_eval_mode === 'asignaturas'
        ? 'Primaria: boleta por campos formativos; captura desglosada por asignaturas.'
        : 'Primaria: boletas y captura por campos formativos (1.º 6–10; 2.º a 6.º 5–10).';
    case 'secundaria':
      return 'Secundaria: evaluación numérica 5–10 por disciplina, agrupada en campos formativos.';
    case 'cam':
      return 'CAM: evaluación cualitativa por campos y/o talleres, con PCA individual.';
    default:
      return '';
  }
}

export function rolPuedeGestionarAlumnos(rol: Rol): boolean {
  return rol === 'director' || rol === 'subdirector' || rol === 'docente' || rol === 'secretaria';
}

export function rolPuedeEditarAlumnos(rol: Rol): boolean {
  return rol === 'director' || rol === 'subdirector' || rol === 'docente';
}

export function rolPuedeVerCalificaciones(rol: Rol): boolean {
  return rol === 'director' || rol === 'subdirector' || rol === 'docente';
}

export const ACCION_LABEL: Record<string, string> = {
  instalacion: 'Instalación',
  login: 'Inicio de sesión',
  login_fallido: 'Intento fallido',
  login_rechazado: 'Acceso rechazado',
  cambio_password: 'Cambio de contraseña',
  password_reseteado: 'Contraseña restablecida',
  usuario_creado: 'Usuario creado',
  usuario_actualizado: 'Usuario actualizado',
  grupo_creado: 'Grupo creado',
  grupo_actualizado: 'Grupo actualizado',
  grupos_desasignados: 'Grupos sin docente',
  alumno_inscrito: 'Alumno inscrito',
  alumno_actualizado: 'Alumno actualizado',
  alumno_baja: 'Baja de alumno',
  pca_actualizada: 'PCA actualizada',
  asistencia_guardada: 'Asistencia guardada',
  asistencia_cerrada: 'Asistencia cerrada',
  calificaciones_guardadas: 'Calificaciones guardadas',
  rostro_inscrito: 'Rostro inscrito',
  autoridad_activada: 'Autoridad activada',
  autoridad_creada: 'Autoridad creada',
  autoridad_cesada: 'Autoridad cesada',
  autoridad_reactivada: 'Autoridad reactivada',
  codigo_autoridad_regenerado: 'Código de autoridad regenerado',
  director_asignado: 'Director(a) asignado(a)',
  director_restituido: 'Director(a) restituido(a)',
  direccion_entregada: 'Dirección entregada',
  evidencia_acto_consultada: 'Evidencia de acto consultada',
  autoridad_recuperada: 'Contraseña de autoridad recuperada',
  rescate_autoridad: 'Rescate local de autoridad',
  codigos_recuperacion_regenerados: 'Códigos de recuperación regenerados',
  solicitud_acto_creada: 'Solicitud de acto creada',
  solicitud_acto_firmada: 'Solicitud de acto firmada',
  solicitud_acto_rechazada: 'Solicitud de acto rechazada',
  solicitud_acto_ejecutada: 'Solicitud de acto ejecutada',
  solicitud_acto_cancelada: 'Solicitud de acto cancelada',
  solicitud_evidencia_consultada: 'Evidencia de solicitud consultada',
  cobertura_creada: 'Cobertura temporal creada',
  cobertura_finalizada: 'Cobertura temporal finalizada',
  cobertura_permanente: 'Cobertura convertida en permanente',
  base_bloqueada_manual: 'Base bloqueada (manual)',
  base_bloqueada_inactividad: 'Base bloqueada (inactividad)',
  base_desbloqueada: 'Base desbloqueada por inicio de sesión',
  rostro_eliminado: 'Plantillas faciales eliminadas',
  reporte_boletas: 'Boletas PDF',
  reporte_calificaciones_xlsx: 'Concentrado XLSX',
  reporte_asistencia_pdf: 'Asistencia PDF',
  reporte_asistencia_xlsx: 'Asistencia XLSX',
  reporte_resumen_grupo: 'Resumen de grupo PDF',
  respaldo_manual: 'Respaldo manual',
  respaldo_automatico: 'Respaldo automático',
  respaldo_restaurado: 'Respaldo restaurado',
  restauracion_iniciada: 'Restauración iniciada',
  llave_maestra_validada: 'Llave maestra validada',
  exportacion_base_abierta: 'Exportación de base abierta',
  custodia_inscrita: 'Custodia inscrita',
  configuracion_actualizada: 'Configuración actualizada',
};

export function accionLabel(accion: string): string {
  return ACCION_LABEL[accion] ?? accion.replace(/_/g, ' ');
}

export function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

export function parseNum(v: string): number | null {
  if (v.trim() === '') return null;
  const n = Number(v);
  return Number.isFinite(n) ? n : null;
}
