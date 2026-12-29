// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  CalendarRange,
  FileBarChart2,
  FileSpreadsheet,
  FileText,
  History,
  Info,
  ShieldAlert,
  UsersRound,
} from 'lucide-react';
import { api, apiDownload } from '../api';
import { useAuth, useToast } from '../context';
import type { Classroom, ReportHistoryRow, Student } from '../types';
import { EmptyState, Field, LoadingBlock, PageHead, Spinner, cx } from '../components/ui';
import { accionLabel, addDaysISO, currentPeriodo, fmtDate, fmtDateTime, todayISO, classroomDisplayName } from '../utils';

type ReportKey = 'boletas' | 'grades' | 'summary' | 'attendancePdf' | 'attendanceXlsx';

export function ReportsPage() {
  const { session } = useAuth();
  const toast = useToast();
  const rol = session!.user.rol;
  const esSecretaria = rol === 'secretaria';
  const [classrooms, setClassrooms] = useState<Classroom[]>([]);
  const [classroomId, setClassroomId] = useState<number | null>(null);
  const [periodo, setPeriodo] = useState(() => currentPeriodo(session!.periods));
  const [desde, setDesde] = useState(() => addDaysISO(todayISO(), -29));
  const [hasta, setHasta] = useState(() => todayISO());
  const [students, setStudents] = useState<Student[]>([]);
  const [studentId, setStudentId] = useState<string>('');
  const [loading, setLoading] = useState(true);
  const [history, setHistory] = useState<ReportHistoryRow[]>([]);
  const [busy, setBusy] = useState<ReportKey | null>(null);

  const loadHistory = useCallback(async () => {
    if (esSecretaria) return;
    try {
      setHistory(await api<ReportHistoryRow[]>('/api/reports/history'));
    } catch {
      setHistory([]);
    }
  }, [esSecretaria]);

  useEffect(() => {
    (async () => {
      try {
        const cs = await api<Classroom[]>('/api/classrooms');
        setClassrooms(cs);
        const first = cs.find((c) => c.activo) ?? cs[0];
        if (first) setClassroomId(first.id);
      } catch (e) {
        toast.error((e as Error).message);
      } finally {
        setLoading(false);
      }
    })();
    void loadHistory();
  }, [loadHistory, toast]);

  useEffect(() => {
    setStudentId('');
    if (classroomId === null) {
      setStudents([]);
      return;
    }
    api<Student[]>(`/api/classrooms/${classroomId}/students?include_inactive=false`)
      .then(setStudents)
      .catch(() => setStudents([]));
  }, [classroomId]);

  const selectedClassroom = useMemo(() => classrooms.find((c) => c.id === classroomId) ?? null, [classrooms, classroomId]);

  const generate = async (key: ReportKey) => {
    if (classroomId === null) return;
    if ((key === 'attendancePdf' || key === 'attendanceXlsx') && (!desde || !hasta || desde > hasta)) {
      toast.error('Revisa el rango de fechas: la fecha inicial debe ser anterior o igual a la final.');
      return;
    }
    setBusy(key);
    const base = { classroom_id: classroomId, periodo, student_ids: null as number[] | null, desde: null as string | null, hasta: null as string | null };
    try {
      let fn = '';
      const grupo = selectedClassroom?.nombre ?? 'grupo';
      const slug = grupo.toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '') || 'grupo';
      if (key === 'boletas') {
        fn = await apiDownload('/api/reports/boletas', { ...base, student_ids: studentId ? [Number(studentId)] : null }, `boletas_${slug}_P${periodo}.pdf`);
      } else if (key === 'grades') {
        fn = await apiDownload('/api/reports/calificaciones.xlsx', base, `calificaciones_${slug}_P${periodo}.xlsx`);
      } else if (key === 'summary') {
        fn = await apiDownload('/api/reports/resumen.pdf', base, `resumen_${slug}_P${periodo}.pdf`);
      } else if (key === 'attendancePdf') {
        fn = await apiDownload('/api/reports/asistencia.pdf', { ...base, desde, hasta }, `asistencia_${slug}.pdf`);
      } else {
        fn = await apiDownload('/api/reports/asistencia.xlsx', { ...base, desde, hasta }, `asistencia_${slug}.xlsx`);
      }
      toast.success(`Reporte generado: ${fn}. Si tu navegador lo solicita, elige dónde guardarlo.`);
      void loadHistory();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setBusy(null);
    }
  };

  if (loading) {
    return <div className="page"><div className="card"><LoadingBlock label="Preparando reportes…" /></div></div>;
  }

  return (
    <div className="page">
      <PageHead
        title="Reportes"
        subtitle="Genera documentos en PDF y hojas de cálculo para entregar a familias, docentes o autoridades escolares. Todo se produce en el equipo anfitrión, sin internet."
      />

      {!esSecretaria && (
        <div className="callout callout-info mb-2">
          <Info size={18} />
          <div>
            <strong>Entrega de reportes.</strong> Las boletas incluyen los tres periodos y las observaciones capturadas. Para que los promedios
            finales y la situación de acreditación aparezcan completos, captura los tres periodos del ciclo. Al generar un reporte queda registrado en la bitácora.
          </div>
        </div>
      )}
      {esSecretaria && (
        <div className="callout callout-info mb-2">
          <ShieldAlert size={18} />
          <span>Como secretaría solo puedes generar reportes de asistencia. Las boletas y concentrados de calificaciones corresponden al personal docente y al director.</span>
        </div>
      )}

      {classrooms.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<FileBarChart2 size={27} />}
            title="No hay grupos disponibles"
            text={['director', 'subdirector'].includes(rol) ? 'Crea un grupo y captura información para poder generar reportes.' : 'El director aún no te ha asignado grupos o no hay grupos activos.'}
            action={['director', 'subdirector'].includes(rol) ? <Link to="/grupos" className="btn btn-primary">Ir a Grupos</Link> : undefined}
          />
        </div>
      ) : (
        <>
          <div className="card card-pad mb-2">
            <div className="toolbar">
              <Field label="Grupo">
                <select className="select" value={classroomId ?? ''} onChange={(e) => setClassroomId(Number(e.target.value))}>
                  {classrooms.map((c) => (
                    <option key={c.id} value={c.id}>{classroomDisplayName(c, session!.user.id)}{c.activo ? '' : ' (inactivo)'} · {c.students_count} alumno{c.students_count === 1 ? '' : 's'}</option>
                  ))}
                </select>
              </Field>
              {!esSecretaria && (
                <Field label="Periodo de evaluación">
                  <select className="select" value={periodo} onChange={(e) => setPeriodo(Number(e.target.value))}>
                    {session!.periods.map((p) => <option key={p.numero} value={p.numero}>{p.nombre} ({p.inicio} a {p.fin})</option>)}
                  </select>
                </Field>
              )}
              <Field label="Desde (asistencia)">
                <input className="input" type="date" value={desde} onChange={(e) => setDesde(e.target.value)} />
              </Field>
              <Field label="Hasta (asistencia)">
                <input className="input" type="date" value={hasta} onChange={(e) => setHasta(e.target.value)} />
              </Field>
              <div className="grow" />
              <span className="badge badge-green" style={{ marginBottom: 6 }}><CalendarRange size={12} /> Ciclo {session!.school.ciclo_escolar}</span>
            </div>
          </div>

          <div className="report-grid mb-3">
            {!esSecretaria && (
              <div className="card report-card">
                <div className="report-icon" style={{ background: 'var(--mint-bg)', color: 'var(--mint-fg)' }}><FileText size={20} /></div>
                <div>
                  <h3>Boletas de evaluación / Informe CAM</h3>
                  <p>PDF con una boleta por alumno, formato horizontal inspirado en los formatos oficiales DGAIR: calificaciones o niveles por periodo, promedio final, asistencia, observaciones y firmas. En CAM incluye PCA.</p>
                </div>
                <div className="fields">
                  <div className="field full">
                    <label>Alcance</label>
                    <select className="select select-sm" value={studentId} onChange={(e) => setStudentId(e.target.value)}>
                      <option value="">Todo el grupo ({students.length} alumnos)</option>
                      {students.map((s) => <option key={s.id} value={s.id}>{s.nombre_completo}</option>)}
                    </select>
                  </div>
                </div>
                <button type="button" className="btn btn-primary btn-block" onClick={() => void generate('boletas')} disabled={busy !== null || students.length === 0}>
                  {busy === 'boletas' ? <Spinner size={15} /> : <FileText size={16} />} Generar boletas PDF
                </button>
              </div>
            )}

            {!esSecretaria && (
              <div className="card report-card">
                <div className="report-icon" style={{ background: 'var(--blue-bg)', color: 'var(--blue-fg)' }}><FileSpreadsheet size={20} /></div>
                <div>
                  <h3>Concentrado de calificaciones</h3>
                  <p>Hoja de cálculo Excel (.xlsx) del grupo y periodo seleccionados: una fila por alumno, una columna por rubro, promedio o % de logro, más hoja de observaciones.</p>
                </div>
                <div className="fields">
                  <div className="field full"><label>Contenido</label><div className="small muted">Calificaciones o niveles del {session!.periods.find((p) => p.numero === periodo)?.nombre.toLowerCase()}, con formato y filtros.</div></div>
                </div>
                <button type="button" className="btn btn-primary btn-block" onClick={() => void generate('grades')} disabled={busy !== null || students.length === 0}>
                  {busy === 'grades' ? <Spinner size={15} /> : <FileSpreadsheet size={16} />} Generar concentrado XLSX
                </button>
              </div>
            )}

            {!esSecretaria && (
              <div className="card report-card">
                <div className="report-icon" style={{ background: 'var(--lav-bg)', color: 'var(--lav-fg)' }}><FileBarChart2 size={20} /></div>
                <div>
                  <h3>Resumen de desempeño del grupo</h3>
                  <p>PDF ejecutivo para el colectivo docente o la dirección: indicadores, resultados por rubro con barras, alumnos que requieren acompañamiento y lectura pedagógica.</p>
                </div>
                <div className="fields">
                  <div className="field full"><label>Contenido</label><div className="small muted">Analítica del {session!.periods.find((p) => p.numero === periodo)?.nombre.toLowerCase()} y recomendaciones generales.</div></div>
                </div>
                <button type="button" className="btn btn-primary btn-block" onClick={() => void generate('summary')} disabled={busy !== null || students.length === 0}>
                  {busy === 'summary' ? <Spinner size={15} /> : <FileBarChart2 size={16} />} Generar resumen PDF
                </button>
              </div>
            )}

            <div className="card report-card">
              <div className="report-icon" style={{ background: 'var(--amber-bg)', color: 'var(--amber-fg)' }}><UsersRound size={20} /></div>
              <div>
                <h3>Lista de asistencia</h3>
                <p>PDF con el resumen de asistencias, faltas, retardos y justificaciones por alumno en el rango de fechas, con semáforo respecto a la meta del plantel.</p>
              </div>
              <div className="fields">
                <div className="field full"><label>Rango</label><div className="small muted">{fmtDate(desde)} a {fmtDate(hasta)}</div></div>
              </div>
              <button type="button" className="btn btn-primary btn-block" onClick={() => void generate('attendancePdf')} disabled={busy !== null || students.length === 0}>
                {busy === 'attendancePdf' ? <Spinner size={15} /> : <FileText size={16} />} Generar asistencia PDF
              </button>
            </div>

            <div className="card report-card">
              <div className="report-icon" style={{ background: 'var(--teal-bg)', color: 'var(--teal-fg)' }}><FileSpreadsheet size={20} /></div>
              <div>
                <h3>Asistencia para Excel</h3>
                <p>Hoja de cálculo con la matriz de alumnos por día (P/A/R/J) y columnas resumen. Incluye una hoja con el detalle de sesiones registradas.</p>
              </div>
              <div className="fields">
                <div className="field full"><label>Rango</label><div className="small muted">{fmtDate(desde)} a {fmtDate(hasta)}</div></div>
              </div>
              <button type="button" className="btn btn-primary btn-block" onClick={() => void generate('attendanceXlsx')} disabled={busy !== null || students.length === 0}>
                {busy === 'attendanceXlsx' ? <Spinner size={15} /> : <FileSpreadsheet size={16} />} Generar asistencia XLSX
              </button>
            </div>
          </div>

          {students.length === 0 && selectedClassroom && (
            <div className="callout callout-warn mb-2"><ShieldAlert size={18} /><span>El grupo {selectedClassroom.nombre} no tiene alumnos activos; no se pueden generar reportes. Inscribe alumnos primero.</span></div>
          )}

          {!esSecretaria && (
            <div className="card card-pad">
              <div className="card-head">
                <div>
                  <div className="card-title"><History size={16} style={{ verticalAlign: -3, marginRight: 6 }} />Historial de reportes generados</div>
                  <div className="card-sub">Registro de auditoría de los últimos 60 reportes</div>
                </div>
              </div>
              {history.length === 0 ? (
                <div className="small muted">Aún no se han generado reportes.</div>
              ) : (
                <div className="table-wrap">
                  <table className="table compact" style={{ minWidth: 620 }}>
                    <thead><tr><th>Fecha</th><th>Usuario</th><th>Reporte</th><th>Detalle</th></tr></thead>
                    <tbody>
                      {history.map((h) => (
                        <tr key={h.id}>
                          <td style={{ whiteSpace: 'nowrap' }}>{fmtDateTime(h.ts)}</td>
                          <td>{h.username}</td>
                          <td><span className="badge badge-green">{accionLabel(h.accion)}</span></td>
                          <td className="small muted">{h.detalle}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
}
