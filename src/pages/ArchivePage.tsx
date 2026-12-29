// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  Archive,
  CalendarRange,
  CheckCircle2,
  FileText,
  GraduationCap,
  Info,
  Lock,
  RefreshCw,
  Search,
  ShieldCheck,
  UserRound,
} from 'lucide-react';
import { api } from '../api';
import { useAuth } from '../context';
import type {
  ArchiveAttendanceRow,
  ArchiveGradeRow,
  ArchiveInfo,
  ArchiveStudentDetail,
  ArchiveStudentSummary,
} from '../types';
import { Avatar, EmptyState, LoadingBlock, Msg, PageHead, Spinner, cx } from '../components/ui';
import { campoNombre, fmtBytes, fmtDate, fmtDateTime, nivelLogroLabel, nivelNombre } from '../utils';

const ESTADO_LABEL: Record<string, string> = {
  presente: 'Presente',
  ausente: 'Ausente',
  retardo: 'Retardo',
  justificado: 'Justificado',
  pendiente: 'Pendiente',
};

function estadoBadge(estado: string): string {
  switch (estado) {
    case 'presente': return 'badge-green';
    case 'ausente': return 'badge-red';
    case 'retardo': return 'badge-amber';
    case 'justificado': return 'badge-blue';
    default: return 'badge-gray';
  }
}

export function ArchivePage() {
  const { session } = useAuth();
  const esDirector = session!.user.rol === 'director';
  const [archives, setArchives] = useState<ArchiveInfo[] | null>(null);
  const [archivesError, setArchivesError] = useState<string | null>(null);
  const [archiveId, setArchiveId] = useState<number | null>(null);
  const [query, setQuery] = useState('');
  const [students, setStudents] = useState<ArchiveStudentSummary[]>([]);
  const [studentsLoading, setStudentsLoading] = useState(false);
  const [studentsError, setStudentsError] = useState<string | null>(null);
  const [selectedStudent, setSelectedStudent] = useState<number | null>(null);
  const [detail, setDetail] = useState<ArchiveStudentDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(null);

  const loadArchives = useCallback(async () => {
    setArchivesError(null);
    setArchives(null);
    try {
      const list = await api<ArchiveInfo[]>('/api/archives');
      setArchives(list);
      setArchiveId((current) => (current && list.some((a) => a.id === current) ? current : list[0]?.id ?? null));
    } catch (e) {
      setArchivesError((e as Error).message);
      setArchives([]);
    }
  }, []);

  useEffect(() => {
    void loadArchives();
  }, [loadArchives]);

  const selectedArchive = useMemo(() => archives?.find((a) => a.id === archiveId) ?? null, [archives, archiveId]);

  // Lista de alumnos: se consulta al cambiar de archivo o al escribir (con retardo breve).
  useEffect(() => {
    setSelectedStudent(null);
    setDetail(null);
    setDetailError(null);
    setStudents([]);
    setStudentsError(null);
    if (archiveId === null || !selectedArchive?.disponible) return;
    let cancelled = false;
    setStudentsLoading(true);
    const timer = window.setTimeout(async () => {
      try {
        const list = await api<ArchiveStudentSummary[]>(`/api/archives/${archiveId}/students?q=${encodeURIComponent(query.trim())}`);
        if (!cancelled) setStudents(list);
      } catch (e) {
        if (!cancelled) setStudentsError((e as Error).message);
      } finally {
        if (!cancelled) setStudentsLoading(false);
      }
    }, 260);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [archiveId, query, selectedArchive?.disponible]);

  // Detalle: solo se pide al elegir un alumno; el archivo se abre en el servidor y se cierra al responder.
  useEffect(() => {
    setDetail(null);
    setDetailError(null);
    if (archiveId === null || selectedStudent === null) return;
    let cancelled = false;
    setDetailLoading(true);
    api<ArchiveStudentDetail>(`/api/archives/${archiveId}/students/${selectedStudent}`)
      .then((d) => { if (!cancelled) setDetail(d); })
      .catch((e) => { if (!cancelled) setDetailError((e as Error).message); })
      .finally(() => { if (!cancelled) setDetailLoading(false); });
    return () => { cancelled = true; };
  }, [archiveId, selectedStudent]);

  if (archives === null) {
    return <div className="page"><div className="card"><LoadingBlock label="Consultando archivos escolares…" /></div></div>;
  }
  if (archivesError) {
    return (
      <div className="page">
        <PageHead title="Archivo escolar" />
        <div className="card"><EmptyState icon={<Archive size={27} />} title="No se pudo consultar el archivo" text={archivesError} action={<button type="button" className="btn btn-primary" onClick={() => void loadArchives()}><RefreshCw size={15} /> Reintentar</button>} /></div>
      </div>
    );
  }

  return (
    <div className="page">
      <PageHead
        title="Archivo escolar"
        subtitle="Expedientes de alumnos egresados en ciclos cerrados. Los archivos están cifrados, viven fuera de la base activa y solo se abren cuando consultas un alumno."
        actions={<span className="badge badge-lav"><Lock size={12} /> Solo lectura</span>}
      />

      {archives.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<Archive size={27} />}
            title="Aún no hay archivos de ciclos cerrados"
            text="Cuando el director cierre un ciclo y haya alumnos egresados, AulaMX creará un archivo cifrado con sus expedientes. Solo entonces aparecerán aquí para consulta."
            action={esDirector ? <Link to="/cierre" className="btn btn-primary"><GraduationCap size={16} /> Ir a Cierre de ciclo</Link> : undefined}
          />
        </div>
      ) : (
        <>
          <div className="callout callout-info mb-2">
            <ShieldCheck size={18} />
            <div>
              <strong>Archivo externo bajo demanda.</strong> La base activa solo guarda el registro del archivo y la llave envuelta. Al elegir un alumno,
              el servidor descifra y abre el archivo <code>.aulamxarch</code> en modo solo lectura, devuelve la ficha y lo cierra de inmediato. Los
              egresados no aparecen en listas, pases de lista ni reportes del ciclo actual.
            </div>
          </div>

          <div className="archive-layout">
            <div className="stack" style={{ position: 'sticky', top: 18 }}>
              <div className="card card-pad">
                <div className="field">
                  <label>Archivo de ciclo</label>
                  <select className="select" value={archiveId ?? ''} onChange={(e) => { setArchiveId(Number(e.target.value)); setQuery(''); }}>
                    {archives.map((a) => (
                      <option key={a.id} value={a.id}>Ciclo {a.ciclo_escolar} · {a.students_count} alumno(s) · {fmtDate(a.created_at)}</option>
                    ))}
                  </select>
                </div>
                {selectedArchive && (
                  <div className="stack mt-2" style={{ gap: 7 }}>
                    <div className="row row-wrap" style={{ gap: 6 }}>
                      <span className={cx('badge', selectedArchive.disponible ? 'badge-green' : 'badge-red')}>
                        {selectedArchive.disponible ? <CheckCircle2 size={12} /> : <Info size={12} />}
                        {selectedArchive.disponible ? 'Disponible' : 'Archivo físico no encontrado'}
                      </span>
                      <span className="badge badge-gray">{fmtBytes(selectedArchive.size_bytes)}</span>
                      <span className="badge badge-gray">{selectedArchive.classrooms_count} grupo(s)</span>
                    </div>
                    <div className="tiny muted">
                      <strong>{selectedArchive.label}</strong><br />
                      Cerrado: {fmtDateTime(selectedArchive.created_at)}<br />
                      Archivo: <code>{selectedArchive.filename}</code><br />
                      SHA-256: <code title={selectedArchive.sha256}>{selectedArchive.sha256.slice(0, 20)}…</code>
                    </div>
                    {!selectedArchive.disponible && (
                      <div className="callout callout-warn">
                        <Info size={17} />
                        <span>El archivo físico no está en <code>archives/</code> ni en la carpeta de respaldos. Copia la carpeta <code>archives</code> del respaldo a este equipo para consultarlo.</span>
                      </div>
                    )}
                  </div>
                )}
              </div>

              {selectedArchive?.disponible && (
                <div className="card card-pad">
                  <div className="field">
                    <label>Buscar alumno en este archivo</label>
                    <div style={{ position: 'relative' }}>
                      <Search size={15} style={{ position: 'absolute', left: 10, top: '50%', transform: 'translateY(-50%)', color: 'var(--muted)' }} />
                      <input className="input" style={{ paddingLeft: 32 }} placeholder="Nombre, apellidos o CURP…" value={query} onChange={(e) => setQuery(e.target.value)} />
                    </div>
                  </div>
                  <div className="stack mt-2" style={{ gap: 5, maxHeight: 460, overflowY: 'auto' }}>
                    {studentsLoading && students.length === 0 && <div className="loading-block" style={{ padding: 20 }}><Spinner size={16} /> Abriendo archivo…</div>}
                    {studentsError && <Msg kind="error">{studentsError}</Msg>}
                    {!studentsLoading && !studentsError && students.length === 0 && <div className="small muted" style={{ padding: '8px 2px' }}>Sin resultados en este archivo.</div>}
                    {students.map((s) => (
                      <button
                        key={s.id}
                        type="button"
                        className={cx('archive-student-btn', selectedStudent === s.id && 'active')}
                        onClick={() => setSelectedStudent(s.id)}
                      >
                        <Avatar name={s.nombre_completo} size="sm" />
                        <span style={{ flex: 1, minWidth: 0 }}>
                          <strong>{s.nombre_completo}</strong>
                          <small>{s.curp ?? 'Sin CURP'} · {s.grado > 0 ? `${s.grado}°` : nivelNombre(s.nivel)} · {s.classroom_nombre}</small>
                        </span>
                      </button>
                    ))}
                  </div>
                  {students.length > 0 && <div className="tiny muted mt-2">{students.length} expediente(s) en este archivo{query.trim() ? ' para la búsqueda' : ''}.</div>}
                </div>
              )}
            </div>

            <div className="stack">
              {selectedStudent === null && (
                <div className="card">
                  <EmptyState
                    icon={<UserRound size={27} />}
                    title="Selecciona un alumno archivado"
                    text="Elige un archivo de ciclo y luego un alumno de la lista para ver su ficha de solo lectura: datos, calificaciones, observaciones, asistencias y PCA."
                  />
                </div>
              )}
              {detailLoading && <div className="card"><LoadingBlock label="Abriendo expediente desde el archivo cifrado…" /></div>}
              {detailError && <div className="card card-pad"><Msg kind="error">{detailError}</Msg></div>}
              {detail && !detailLoading && <ArchiveDetailView detail={detail} />}
            </div>
          </div>
        </>
      )}
    </div>
  );
}

function ArchiveDetailView({ detail }: { detail: ArchiveStudentDetail }) {
  const s = detail.student;
  const gradesByItem = useMemo(() => {
    const map = new Map<number, { first: ArchiveGradeRow; periods: Map<number, ArchiveGradeRow> }>();
    for (const g of detail.grades) {
      let entry = map.get(g.item_id);
      if (!entry) {
        entry = { first: g, periods: new Map() };
        map.set(g.item_id, entry);
      }
      entry.periods.set(g.periodo, g);
    }
    return Array.from(map.values()).sort((a, b) => a.first.item_id - b.first.item_id);
  }, [detail.grades]);
  const observations = detail.grades.filter((g) => g.observacion.trim());
  const pca = detail.pca;
  const pcaHasContent = !!pca && [pca.diagnostico, pca.apoyos, pca.ajustes, pca.metas].some((v) => v.trim());
  const att = detail.attendance_summary;

  return (
    <>
      <div className="card card-pad">
        <div className="detail-hero">
          <Avatar name={s.nombre_completo} size="xl" />
          <div className="who">
            <h2 style={{ fontSize: 24, letterSpacing: '-0.02em' }}>{s.nombre_completo}</h2>
            <div className="row row-wrap" style={{ marginTop: 6 }}>
              <span className="badge badge-lav"><Archive size={12} /> Archivo ciclo {detail.ciclo_escolar}</span>
              <span className="badge badge-gray">CURP {s.curp ?? 'no registrada'}</span>
              <span className="badge badge-green">{s.classroom_nombre} · {nivelNombre(s.nivel)} {s.grado > 0 ? `${s.grado}°` : ''}</span>
              <span className="badge badge-amber"><GraduationCap size={12} /> Egreso: {fmtDate(s.fecha_egreso)}</span>
            </div>
            <div className="small muted mt-1">
              {s.motivo} · Docente: {s.teacher_name ?? 'No registrado'} · {detail.school_name} (CCT {detail.cct})
            </div>
          </div>
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-title mb-2">Datos de contacto y notas</div>
        <div className="form-grid">
          <DataItem label="Madre, padre o tutor" value={s.tutor_nombre || '—'} />
          <DataItem label="Teléfono" value={s.tutor_telefono || '—'} />
          <DataItem label="Correo" value={s.tutor_email || '—'} className="span-2" />
          <DataItem label="Domicilio" value={s.direccion || '—'} className="span-2" />
          <DataItem label="Fecha de nacimiento" value={s.fecha_nacimiento ? fmtDate(s.fecha_nacimiento) : '—'} />
          <DataItem label="Sexo" value={s.sexo === 'F' ? 'Mujer' : s.sexo === 'M' ? 'Hombre' : s.sexo === 'X' ? 'No binario / otro' : 'No especificado'} />
          <DataItem label="Condición / apoyo relevante" value={s.discapacidad || '—'} className="span-2" />
          <DataItem label="Notas" value={s.notas || '—'} className="span-2" />
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-head">
          <div>
            <div className="card-title"><FileText size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Calificaciones y observaciones</div>
            <div className="card-sub">Instantánea al momento del cierre de ciclo · {detail.periods.map((p) => p.nombre).join(' · ')}</div>
          </div>
          <span className="badge badge-gray">{detail.grades.length} registro(s)</span>
        </div>
        {gradesByItem.length === 0 ? (
          <div className="callout callout-info"><Info size={18} /><span>Este expediente no contiene calificaciones ni niveles registrados.</span></div>
        ) : (
          <div className="table-wrap">
            <table className="table compact" style={{ minWidth: 560 }}>
              <thead>
                <tr>
                  <th>Campo / rubro</th>
                  {detail.periods.map((p) => <th key={p.numero} className="num">{p.nombre.replace('Periodo', 'P')}</th>)}
                </tr>
              </thead>
              <tbody>
                {gradesByItem.map(({ first, periods }) => (
                  <tr key={first.item_id}>
                    <td>
                      <strong style={{ fontWeight: 640 }}>{first.item_nombre}</strong>
                      <div className="tiny muted">{campoNombre(first.campo)}{first.tipo === 'campo' ? ' · Campo formativo' : first.tipo === 'taller' ? ' · Taller' : ''}{!first.acreditable ? ' · No acreditable' : ''}</div>
                    </td>
                    {detail.periods.map((p) => {
                      const g = periods.get(p.numero);
                      const has = !!g && (g.calificacion !== null || g.nivel !== null);
                      const txt = g ? (g.nivel ? nivelLogroLabel(g.nivel) : g.calificacion ?? '—') : '—';
                      const cls = !has ? 'badge-gray' : g!.nivel ? (g!.nivel === 'requiere_apoyo' ? 'badge-red' : g!.nivel === 'en_proceso' ? 'badge-amber' : g!.nivel === 'logrado' ? 'badge-green' : 'badge-blue') : (g!.calificacion! >= 8 ? 'badge-green' : g!.calificacion! >= 6 ? 'badge-amber' : 'badge-red');
                      return <td key={p.numero} className="num"><span className={cx('badge', cls)}>{has ? txt : '—'}</span></td>;
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        {observations.length > 0 && (
          <div className="mt-3">
            <div className="field-label mb-2">Observaciones y sugerencias</div>
            <div className="stack" style={{ gap: 9 }}>
              {observations.map((g, i) => (
                <div key={`${g.item_id}-${g.periodo}-${i}`} style={{ borderLeft: '3px solid var(--primary-soft-2)', paddingLeft: 10 }}>
                  <div className="tiny strong" style={{ color: 'var(--muted)' }}>{g.item_nombre} · Periodo {g.periodo}</div>
                  <div className="small" style={{ marginTop: 2, whiteSpace: 'pre-wrap' }}>{g.observacion}</div>
                </div>
              ))}
            </div>
          </div>
        )}
      </div>

      <div className="card card-pad">
        <div className="card-head">
          <div>
            <div className="card-title">Asistencia</div>
            <div className="card-sub">Registro conservado en el archivo del ciclo</div>
          </div>
          <span className="badge badge-teal"><CalendarRange size={12} /> {att.total} día(s)</span>
        </div>
        <div className="status-tabs">
          <span className="stat-chip green">Presentes <b>{att.presentes}</b></span>
          <span className="stat-chip red">Ausentes <b>{att.ausentes}</b></span>
          <span className="stat-chip amber">Retardos <b>{att.retardos}</b></span>
          <span className="stat-chip blue">Justificados <b>{att.justificados}</b></span>
          <span className="stat-chip gray">% asistencia <b>{att.total > 0 ? `${Math.round(((att.presentes + att.retardos + att.justificados) * 100) / att.total)}%` : '—'}</b></span>
        </div>
        {detail.attendance.length === 0 ? (
          <div className="small muted">Sin registros de asistencia en este expediente.</div>
        ) : (
          <div className="table-wrap" style={{ maxHeight: 260, overflowY: 'auto' }}>
            <table className="table compact" style={{ minWidth: 460 }}>
              <thead><tr><th>Fecha</th><th>Estado</th><th>Observación</th><th>Método</th></tr></thead>
              <tbody>
                {detail.attendance.map((a: ArchiveAttendanceRow) => (
                  <tr key={a.fecha}>
                    <td style={{ whiteSpace: 'nowrap' }}>{fmtDate(a.fecha, { weekday: 'short', day: '2-digit', month: 'short', year: 'numeric' })}</td>
                    <td><span className={cx('badge', estadoBadge(a.estado))}>{ESTADO_LABEL[a.estado] ?? a.estado}</span></td>
                    <td className="small">{a.observacion || '—'}</td>
                    <td className="small muted">{a.metodo}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {pcaHasContent && pca && (
        <div className="card card-pad">
          <div className="card-title mb-2">Propuesta Curricular Adaptada (PCA)</div>
          <div className="form-grid">
            {pca.diagnostico.trim() && <DataItem label="Diagnóstico / barreras" value={pca.diagnostico} className="span-2" />}
            {pca.apoyos.trim() && <DataItem label="Apoyos" value={pca.apoyos} />}
            {pca.ajustes.trim() && <DataItem label="Ajustes razonables" value={pca.ajustes} />}
            {pca.metas.trim() && <DataItem label="Metas y aprendizajes esperados" value={pca.metas} className="span-2" />}
          </div>
        </div>
      )}

      <div className="tiny muted row" style={{ gap: 6 }}>
        <Lock size={13} /> Expediente recuperado de un archivo cifrado de solo lectura. No está cargado en la base activa ni puede modificarse desde este visor.
      </div>
    </>
  );
}

function DataItem({ label, value, className }: { label: string; value: string; className?: string }) {
  return (
    <div className={className}>
      <div className="tiny muted">{label}</div>
      <div style={{ fontSize: 13.4, fontWeight: 560, whiteSpace: 'pre-wrap' }}>{value}</div>
    </div>
  );
}
