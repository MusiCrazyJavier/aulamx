// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import {
  AlertTriangle,
  BarChart3,
  CalendarClock,
  CheckCircle2,
  GraduationCap,
  Pencil,
  Plus,
  School,
  ShieldCheck,
  Trash2,
  UserCog,
  UserRound,
  UsersRound,
  Wrench,
  XCircle,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type { CatalogData, Classroom, ClassroomInput, CoverageRow, Item, UserInfo } from '../types';
import { ConfirmModal, EmptyState, Field, LoadingBlock, Modal, Msg, PageHead, Spinner, cx } from '../components/ui';
import { ROL_LABEL, classroomDisplayName, coverageEstadoLabel, evalModeLabel, fmtDate, fmtDateTime, gradoLabel, isoToInput, nivelNombre, tipoPlantelLabel, todayISO } from '../utils';

const MODE_OPTIONS: Record<string, { id: string; nombre: string; descripcion: string }[]> = {
  cam: [{ id: 'cualitativa', nombre: 'Cualitativa', descripcion: 'Niveles de logro y observaciones por campo/taller, con PCA.' }],
  preescolar: [{ id: 'cualitativa', nombre: 'Cualitativa', descripcion: 'Observaciones y niveles de logro por campo formativo, sin números.' }],
  primaria: [
    { id: 'numerico_campos', nombre: 'Numérica por campos formativos', descripcion: 'Una calificación por cada uno de los cuatro campos.' },
    { id: 'numerico_asignaturas', nombre: 'Numérica por asignaturas', descripcion: 'Captura por asignatura; el campo formativo se calcula por promedio.' },
  ],
  secundaria: [{ id: 'numerico_asignaturas', nombre: 'Numérica por disciplinas', descripcion: 'Escala 5–10 por disciplina, agrupada en campos formativos.' }],
};

function allowedLevels(catalog: CatalogData, tipo: string, camTipo: string | null): string[] {
  const base = catalog.niveles_por_tipo[tipo] ?? [];
  if (tipo !== 'cam') return base;
  if (camTipo === 'laboral') return ['formacion_trabajo'];
  if (camTipo === 'basico') return base.filter((n) => n !== 'formacion_trabajo');
  return base;
}

interface PreviewItem {
  clave: string;
  nombre: string;
  campo: string;
  tipo: string;
}

function classroomToInput(c: Classroom): ClassroomInput {
  return {
    nombre: c.nombre,
    nivel: c.nivel,
    grado: c.grado,
    teacher_id: c.teacher_id,
    eval_mode: c.eval_mode,
    talleres: c.talleres,
    capacidad: c.capacidad,
    activo: c.activo,
  };
}

export function ClassroomsPage() {
  const { session } = useAuth();
  const toast = useToast();
  const navigate = useNavigate();
  const rol = session!.user.rol;
  const puedeGestionar = rol === 'director' || rol === 'subdirector';
  const [classrooms, setClassrooms] = useState<Classroom[]>([]);
  const [catalog, setCatalog] = useState<CatalogData | null>(null);
  const [teachers, setTeachers] = useState<UserInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<Classroom | null>(null);
  const [coverageClassroom, setCoverageClassroom] = useState<Classroom | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const cs = await api<Classroom[]>('/api/classrooms');
      setClassrooms(cs);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
    (async () => {
      try {
        setCatalog(await api<CatalogData>('/api/catalog'));
        if (puedeGestionar) setTeachers(await api<UserInfo[]>('/api/teachers'));
      } catch {
        // el catálogo es opcional para la vista de lista
      }
    })();
  }, [load, puedeGestionar]);

  const openNew = () => {
    setEditing(null);
    setModalOpen(true);
  };
  const openEdit = (c: Classroom) => {
    setEditing(c);
    setModalOpen(true);
  };

  const esDocente = rol === 'docente';
  const misOficiales = esDocente ? classrooms.filter((c) => c.teacher_id === session!.user.id) : classrooms;
  const misCoberturas = esDocente
    ? classrooms.filter((c) => c.coverage_substitute_id === session!.user.id && c.teacher_id !== session!.user.id)
    : [];

  const renderCard = (c: Classroom) => {
    const soySustituto = c.coverage_substitute_id === session!.user.id && c.teacher_id !== session!.user.id;
    return (
      <div key={c.id} className={cx('card classroom-card', !c.activo && 'inactive', soySustituto && 'coverage-card')}>
        <div className="spread" style={{ alignItems: 'flex-start' }}>
          <div>
            <h3>
              {c.nombre}{' '}
              {c.activo ? <span className="badge badge-green">Activo</span> : <span className="badge badge-gray">Inactivo</span>}
              {soySustituto && <span className="badge badge-blue" style={{ marginLeft: 5 }}><CalendarClock size={11} /> Cobertura temporal</span>}
            </h3>
            <div className="small muted" style={{ marginTop: 3 }}>
              {nivelNombre(c.nivel)} · {gradoLabel(c.grado, c.nivel)}{c.fase > 0 ? ` · Fase ${c.fase}` : ''}
            </div>
          </div>
          <span className={cx('badge', c.eval_mode === 'cualitativa' ? 'badge-lav' : 'badge-teal')}>{c.eval_mode === 'cualitativa' ? 'Cualitativa' : c.eval_mode === 'numerico_campos' ? 'Campos' : 'Disciplinas'}</span>
        </div>
        <div className="classroom-meta">
          <span className="badge badge-gray"><UserRound size={12} /> {c.coverage_id && soySustituto ? 'Titular: ' : ''}{c.teacher_name ?? 'Sin docente asignado'}</span>
          <span className="badge badge-gray"><UsersRound size={12} /> {c.students_count} / {c.capacidad} alumnos</span>
          {c.talleres.map((t) => <span key={t} className="badge badge-lav"><Wrench size={11} /> {t}</span>)}
        </div>
        {c.coverage_id && (
          <div className="coverage-strip">
            <CalendarClock size={14} />
            <span>
              <strong>Cobertura:</strong> {c.coverage_substitute_name ?? 'Docente'}{' '}
              {c.coverage_start ? `· ${fmtDate(c.coverage_start)}` : ''}
              {c.coverage_end ? ` a ${fmtDate(c.coverage_end)}` : ' · hasta nuevo aviso'}
            </span>
          </div>
        )}
        <div className="classroom-stats">
          <span><b>{evalModeLabel(c.eval_mode)}</b></span>
        </div>
        <div className="classroom-actions">
          <Link className="btn btn-soft btn-sm" to={`/alumnos?grupo=${c.id}`}><UsersRound size={14} /> Alumnos</Link>
          {rol !== 'secretaria' && c.students_count > 0 && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => navigate(`/grupos/${c.id}/analitica`)}><BarChart3 size={14} /> Analítica</button>
          )}
          {puedeGestionar && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => setCoverageClassroom(c)}>
              <CalendarClock size={14} /> Cobertura
            </button>
          )}
          {puedeGestionar && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={() => openEdit(c)}><Pencil size={14} /> Editar</button>
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="page">
      <PageHead
        title="Grupos y aulas"
        subtitle={
          puedeGestionar
            ? 'Habilita las aulas del plantel, asígnales docente y define su nivel, grado y modelo de evaluación. El docente da de alta a los alumnos en su primer ingreso.'
            : 'Consulta los grupos del plantel, su docente responsable y el modelo de evaluación.'
        }
        actions={
          puedeGestionar ? (
            <button type="button" className="btn btn-primary" onClick={openNew}>
              <Plus size={16} /> Nuevo grupo
            </button>
          ) : undefined
        }
      />

      {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

      {loading ? (
        <div className="card"><LoadingBlock label="Cargando grupos…" /></div>
      ) : classrooms.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<School size={27} />}
            title="Aún no hay grupos configurados"
            text={puedeGestionar ? 'Crea el primer grupo o aula. Por ejemplo: “1° A” de primaria, “Maternal A” de inicial o un taller de formación para el trabajo en CAM.' : 'El director aún no ha creado grupos en el plantel.'}
            action={puedeGestionar ? <button type="button" className="btn btn-primary" onClick={openNew}><Plus size={16} /> Crear primer grupo</button> : undefined}
          />
        </div>
      ) : esDocente ? (
        <div className="stack" style={{ gap: 18 }}>
          {misOficiales.length > 0 && (
            <div>
              <div className="section-label"><UserRound size={15} /> Mis grupos oficiales ({misOficiales.length})</div>
              <div className="classroom-grid">{misOficiales.map(renderCard)}</div>
            </div>
          )}
          {misCoberturas.length > 0 && (
            <div>
              <div className="section-label"><CalendarClock size={15} /> Coberturas temporales ({misCoberturas.length})</div>
              <div className="callout callout-info mb-2">
                <ShieldCheck size={18} />
                <span>Estos grupos pertenecen oficialmente a otro docente. Puedes consultar y capturar asistencia, calificaciones, observaciones, PCA y reportes mientras la cobertura esté activa. Los datos quedan en el expediente de los alumnos del grupo y en la trazabilidad se registra tu cuenta como quien capturó.</span>
              </div>
              <div className="classroom-grid">{misCoberturas.map(renderCard)}</div>
            </div>
          )}
        </div>
      ) : (
        <div className="classroom-grid">
          {classrooms.map(renderCard)}
        </div>
      )}

      {puedeGestionar && catalog && (
        <ClassroomFormModal
          open={modalOpen}
          initial={editing}
          catalog={catalog}
          teachers={teachers}
          onClose={() => setModalOpen(false)}
          onSaved={() => {
            setModalOpen(false);
            void load();
          }}
        />
      )}

      {coverageClassroom && (
        <CoverageModal
          open={!!coverageClassroom}
          classroom={coverageClassroom}
          teachers={teachers}
          onClose={() => setCoverageClassroom(null)}
          onSaved={() => void load()}
        />
      )}

      <div className="callout callout-info mt-3">
        <GraduationCap size={18} />
        <div>
          <strong>Recordatorio pedagógico:</strong> en primaria, la boleta oficial informa por campos formativos (1.º de 6 a 10; 2.º a 6.º de 5 a 10).
          En secundaria se evalúa por disciplina con escala de 5 a 10 y los resultados se agrupan en los cuatro campos formativos. En CAM la evaluación es cualitativa con PCA individual.
        </div>
      </div>
    </div>
  );
}

function CoverageModal({
  open,
  classroom,
  teachers,
  onClose,
  onSaved,
}: {
  open: boolean;
  classroom: Classroom;
  teachers: UserInfo[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [coverages, setCoverages] = useState<CoverageRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [substituteId, setSubstituteId] = useState('');
  const [startDate, setStartDate] = useState(todayISO());
  const [endDate, setEndDate] = useState('');
  const [motivo, setMotivo] = useState('');
  const [busy, setBusy] = useState(false);
  const [confirmAction, setConfirmAction] = useState<{ type: 'end' | 'permanent'; cov: CoverageRow } | null>(null);
  const [actionBusy, setActionBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setCoverages(await api<CoverageRow[]>(`/api/classrooms/${classroom.id}/coverages`));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, [classroom.id]);

  useEffect(() => {
    if (!open) return;
    setSubstituteId('');
    setStartDate(todayISO());
    setEndDate('');
    setMotivo('');
    setError(null);
    setBusy(false);
    void load();
  }, [open, classroom.id, load]);

  const candidates = useMemo(
    () =>
      teachers.filter(
        (t) =>
          t.activo &&
          ['docente', 'subdirector', 'director'].includes(t.rol) &&
          t.id !== classroom.teacher_id,
      ),
    [teachers, classroom.teacher_id],
  );

  const crear = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!substituteId) {
      setError('Selecciona a la persona que cubrirá temporalmente el grupo.');
      return;
    }
    if (!startDate) {
      setError('Indica la fecha de inicio de la cobertura.');
      return;
    }
    if (endDate && endDate < startDate) {
      setError('La fecha de fin no puede ser anterior a la fecha de inicio.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api<CoverageRow>(`/api/classrooms/${classroom.id}/coverages`, {
        method: 'POST',
        body: {
          substitute_user_id: Number(substituteId),
          start_date: startDate,
          end_date: endDate || null,
          motivo: motivo.trim(),
        },
      });
      toast.success('Cobertura temporal registrada. El grupo oficial no cambia.');
      setSubstituteId('');
      setEndDate('');
      setMotivo('');
      await load();
      onSaved();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const runConfirm = async () => {
    if (!confirmAction) return;
    setActionBusy(true);
    try {
      if (confirmAction.type === 'end') {
        await api<CoverageRow>(`/api/coverages/${confirmAction.cov.id}/end`, { method: 'POST', body: { motivo: '' } });
        toast.success('Cobertura finalizada. El sustituto perdió acceso al grupo.');
      } else {
        await api(`/api/coverages/${confirmAction.cov.id}/permanent`, { method: 'POST', body: {} });
        toast.success('La cobertura se convirtió en asignación permanente del grupo.');
      }
      setConfirmAction(null);
      await load();
      onSaved();
    } catch (err) {
      toast.error((err as Error).message);
      await load();
    } finally {
      setActionBusy(false);
    }
  };

  const badgeFor = (estado: string) => {
    switch (estado) {
      case 'activa': return 'badge-green';
      case 'programada': return 'badge-blue';
      case 'vencida': return 'badge-amber';
      case 'convertida': return 'badge-lav';
      default: return 'badge-gray';
    }
  };

  return (
    <>
      <Modal
        open={open}
        onClose={() => { if (!busy && !actionBusy) onClose(); }}
        title={`Coberturas temporales · ${classroom.nombre}`}
        subtitle={`Docente oficial: ${classroom.teacher_name ?? 'sin asignar'}. El grupo conserva su titular; solo se otorga acceso temporal por fechas.`}
        size="lg"
        dismissible={!busy && !actionBusy}
        footer={<button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy || actionBusy}>Cerrar</button>}
      >
        <div className="stack" style={{ gap: 14 }}>
          {error && <Msg kind="error">{error}</Msg>}
          <div className="callout callout-info">
            <CalendarClock size={18} />
            <div>
              <strong>Cómo funciona.</strong> El sustituto puede consultar y capturar asistencia, calificaciones, observaciones, PCA y reportes del
              grupo durante la vigencia. Sus propios grupos oficiales no se mezclan: aparecen en secciones separadas y cada selección identifica
              la cobertura. Los datos quedan en el expediente de los alumnos del grupo y la trazabilidad registra la cuenta que capturó.
              Puede cubrir un docente, personal de dirección o un maestro de otro plantel dado de alta como cuenta de docente (sin grupos oficiales).
            </div>
          </div>

          <form className="card card-pad" style={{ background: 'var(--surface-2)' }} onSubmit={crear}>
            <div className="card-title" style={{ marginBottom: 10 }}>Nueva cobertura temporal</div>
            <div className="form-grid">
              <Field label="Persona que cubrirá el grupo *">
                <select className="select" value={substituteId} onChange={(e) => setSubstituteId(e.target.value)} disabled={busy}>
                  <option value="">Selecciona una cuenta…</option>
                  {candidates.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.nombre} · {ROL_LABEL[t.rol]} (@{t.username}){t.must_change_password ? ' · contraseña temporal pendiente' : ''}
                    </option>
                  ))}
                </select>
                {candidates.length === 0 && (
                  <div className="hint">No hay cuentas académicas activas disponibles. Crea una cuenta en Usuarios (puede ser de un maestro de otro plantel) o activa una existente.</div>
                )}
              </Field>
              <div className="field">
                <label>Motivo (opcional)</label>
                <input className="input" value={motivo} onChange={(e) => setMotivo(e.target.value)} maxLength={500} disabled={busy} placeholder="Ej. Incapacidad médica, comisión, licencia…" />
              </div>
              <Field label="Inicio *">
                <input className="input" type="date" value={startDate} onChange={(e) => setStartDate(e.target.value)} disabled={busy} />
              </Field>
              <Field label="Fin (opcional)" hint="Si se deja vacío, la cobertura sigue hasta que dirección la finalice.">
                <input className="input" type="date" value={endDate} min={startDate} onChange={(e) => setEndDate(e.target.value)} disabled={busy} />
              </Field>
            </div>
            {classroom.coverage_id && (
              <div className="hint mt-1">
                Ya hay una cobertura activa o programada que se cruza con este periodo; finalízala antes de crear otra.
              </div>
            )}
            <div className="row row-wrap mt-2">
              <button type="submit" className="btn btn-primary" disabled={busy || candidates.length === 0}>
                {busy ? <Spinner size={15} /> : <CalendarClock size={15} />} Asignar cobertura temporal
              </button>
              {classroom.coverage_id && (
                <span className="tiny muted">La cobertura vigente no cambia el docente oficial ni fusiona alumnos.</span>
              )}
            </div>
          </form>

          <div>
            <div className="field-label" style={{ marginBottom: 6 }}>Historial de coberturas del grupo</div>
            {loading ? (
              <div className="loading-block"><Spinner /> Cargando coberturas…</div>
            ) : coverages.length === 0 ? (
              <div className="small muted">Este grupo no tiene coberturas registradas. El docente oficial conserva el acceso siempre.</div>
            ) : (
              <div className="stack" style={{ gap: 9 }}>
                {coverages.map((c) => {
                  const openEnded = !c.ended_at && !c.converted_permanent;
                  return (
                    <div key={c.id} className="coverage-row">
                      <div className="spread row-wrap" style={{ alignItems: 'flex-start' }}>
                        <div>
                          <div className="row row-wrap" style={{ gap: 6 }}>
                            <span className={cx('badge', badgeFor(c.estado))}>{coverageEstadoLabel(c.estado)}</span>
                            <strong>{c.substitute_nombre}</strong>
                            <span className="small muted">{ROL_LABEL[c.substitute_rol]} · @{c.substitute_username}</span>
                          </div>
                          <div className="small" style={{ marginTop: 5 }}>
                            <CalendarClock size={13} style={{ verticalAlign: -2, marginRight: 4 }} />
                            {fmtDate(c.start_date)} → {c.end_date ? fmtDate(c.end_date) : 'hasta nuevo aviso'}
                            {' '}· Oficial al crear: {c.official_teacher_name ?? 'sin asignar'}
                          </div>
                          {c.motivo && <div className="small muted" style={{ marginTop: 3 }}>Motivo: {c.motivo}</div>}
                          <div className="tiny muted" style={{ marginTop: 3 }}>
                            Creada por @{c.created_by_username} · {fmtDateTime(c.created_at)}
                            {c.ended_at && c.ended_by_username && <> · Finalizada por @{c.ended_by_username} · {fmtDateTime(c.ended_at)}</>}
                            {c.end_reason && <> · {c.end_reason}</>}
                          </div>
                        </div>
                        {openEnded && (
                          <div className="row row-wrap">
                            {c.estado === 'activa' && (
                              <button type="button" className="btn btn-primary btn-sm" onClick={() => setConfirmAction({ type: 'permanent', cov: c })} disabled={actionBusy}>
                                <CheckCircle2 size={14} /> Hacer permanente
                              </button>
                            )}
                            <button type="button" className="btn btn-secondary btn-sm" onClick={() => setConfirmAction({ type: 'end', cov: c })} disabled={actionBusy}>
                              <XCircle size={14} /> Finalizar
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </Modal>

      <ConfirmModal
        open={!!confirmAction}
        title={confirmAction?.type === 'permanent' ? 'Hacer permanente la cobertura' : 'Finalizar cobertura temporal'}
        confirmLabel={confirmAction?.type === 'permanent' ? 'Sí, hacer permanente' : 'Sí, finalizar cobertura'}
        danger={confirmAction?.type === 'end'}
        busy={actionBusy}
        onClose={() => { if (!actionBusy) setConfirmAction(null); }}
        onConfirm={() => void runConfirm()}
      >
        {confirmAction?.type === 'permanent' ? (
          <p>
            El grupo <strong>{classroom.nombre}</strong> pasará a tener como docente oficial a{' '}
            <strong>{confirmAction.cov.substitute_nombre}</strong> (@{confirmAction.cov.substitute_username}). La cobertura actual se cerrará como
            convertida en permanente y el docente oficial anterior dejará de tener acceso por asignación oficial. Los expedientes de alumnos,
            calificaciones y asistencias se conservan intactos.
          </p>
        ) : (
          <p>
            Se finalizará la cobertura de <strong>{confirmAction?.cov.substitute_nombre}</strong> en <strong>{classroom.nombre}</strong>. El sustituto
            perderá el acceso al grupo; el docente oficial conserva su acceso y todo lo capturado durante la cobertura.
          </p>
        )}
        <Msg kind="info">Ambas acciones quedan registradas en la bitácora de auditoría.</Msg>
      </ConfirmModal>
    </>
  );
}

function ClassroomFormModal({
  open,
  initial,
  catalog,
  teachers,
  onClose,
  onSaved,
}: {
  open: boolean;
  initial: Classroom | null;
  catalog: CatalogData;
  teachers: UserInfo[];
  onClose: () => void;
  onSaved: () => void;
}) {
  const { session } = useAuth();
  const toast = useToast();
  const school = session!.school;
  const tipo = school.tipo_plantel;
  const levels = useMemo(() => allowedLevels(catalog, tipo, school.cam_tipo), [catalog, tipo, school.cam_tipo]);
  const defaultLevel = () => {
    if (initial) return initial.nivel;
    if (tipo !== 'cam') return levels[0] ?? tipo;
    return levels.includes('primaria') ? 'primaria' : levels[0] ?? 'primaria';
  };
  const defaultMode = (nivel: string): string => {
    if (initial) return initial.eval_mode;
    if (tipo === 'cam' || tipo === 'preescolar') return 'cualitativa';
    if (tipo === 'primaria') return school.primaria_eval_mode === 'asignaturas' ? 'numerico_asignaturas' : 'numerico_campos';
    return 'numerico_asignaturas';
  };
  const [nombre, setNombre] = useState('');
  const [nivel, setNivel] = useState(defaultLevel());
  const [grado, setGrado] = useState(1);
  const [evalMode, setEvalMode] = useState('cualitativa');
  const [teacherId, setTeacherId] = useState<string>('');
  const [capacidad, setCapacidad] = useState(30);
  const [activo, setActivo] = useState(true);
  const [talleres, setTalleres] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<{ items: PreviewItem[]; eval_mode: string; limites: { min: number; max: number } | null; modos_permitidos: string[] } | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (initial) {
      const inp = classroomToInput(initial);
      setNombre(inp.nombre);
      setNivel(inp.nivel);
      setGrado(inp.grado);
      setEvalMode(inp.eval_mode ?? defaultMode(inp.nivel));
      setTeacherId(inp.teacher_id ? String(inp.teacher_id) : '');
      setCapacidad(inp.capacidad ?? 30);
      setActivo(inp.activo ?? true);
      setTalleres(inp.talleres ?? []);
    } else {
      const n = defaultLevel();
      const gr = catalog.grados_por_nivel[n]?.[0] ?? 0;
      setNombre('');
      setNivel(n);
      setGrado(gr);
      setEvalMode(defaultMode(n));
      setTeacherId('');
      setCapacidad(30);
      setActivo(true);
      setTalleres([]);
    }
  }, [open, initial]);

  const lockedStructure = !!initial && initial.students_count > 0;
  const lockedGrades = !!initial && initial.students_count > 0; // los talleres solo se permiten editar si no hay alumnos
  const grados = (catalog.grados_por_nivel[nivel] ?? [0]).filter((g) => nivel === 'formacion_trabajo' || nivel === 'inicial' || g >= 1);
  const modesDisponibles = MODE_OPTIONS[tipo] ?? MODE_OPTIONS.primaria;
  const esCam = tipo === 'cam';

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    const talleresActivos = talleres.map((t) => t.trim()).filter(Boolean);
    const q = new URLSearchParams({
      tipo_plantel: tipo,
      nivel,
      grado: String(grado),
      eval_mode: evalMode,
      primaria_eval_mode: school.primaria_eval_mode,
      talleres: talleresActivos.join(','),
    });
    if (school.cam_tipo) q.set('cam_tipo', school.cam_tipo);
    api<{ items: { clave: string; nombre: string; campo: string; tipo: string }[]; eval_mode: string; limites: { min: number; max: number } | null; modos_permitidos: string[] }>(`/api/catalog/curriculum?${q.toString()}`, { silent401: true })
      .then((r) => { if (!cancelled) setPreview(r); })
      .catch(() => { if (!cancelled) setPreview(null); });
    return () => { cancelled = true; };
  }, [open, tipo, nivel, grado, evalMode, talleres, school.primaria_eval_mode, school.cam_tipo]);

  useEffect(() => {
    if (!grados.includes(grado)) setGrado(grados[0] ?? 0);
  }, [nivel]);

  const chooseNivel = (n: string) => {
    setNivel(n);
    const m = defaultMode(n);
    setEvalMode(m);
    const gs = catalog.grados_por_nivel[n] ?? [0];
    setGrado(gs[0] ?? 0);
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!nombre.trim()) {
      setError('Escribe el nombre del grupo (ej. 1° A).');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const body: ClassroomInput = {
        nombre: nombre.trim(),
        nivel,
        grado,
        teacher_id: teacherId ? Number(teacherId) : null,
        eval_mode: evalMode,
        talleres: esCam ? talleres.map((t) => t.trim()).filter(Boolean) : [],
        capacidad,
        activo,
      };
      if (initial) {
        await api(`/api/classrooms/${initial.id}`, { method: 'PUT', body });
        toast.success('Grupo actualizado.');
      } else {
        await api('/api/classrooms', { method: 'POST', body });
        toast.success('Grupo creado correctamente.');
      }
      onSaved();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const previewItems = preview?.items ?? [];
  const fieldsInPreview = Array.from(new Set(previewItems.map((i) => i.campo)));
  const teacherOptions = teachers.filter((t) => ['docente', 'director', 'subdirector'].includes(t.rol) && (t.activo || String(t.id) === teacherId));

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title={initial ? `Editar grupo · ${initial.nombre}` : 'Nuevo grupo o aula'}
      subtitle={tipoPlantelLabel(tipo, school.cam_tipo)}
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="classroom-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : initial ? <Pencil size={15} /> : <Plus size={16} />}
            {initial ? 'Guardar cambios' : 'Crear grupo'}
          </button>
        </>
      }
    >
      <form id="classroom-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        {lockedStructure && (
          <div className="callout callout-info">
            <GraduationCap size={18} />
            <span>Este grupo ya tiene alumnos. Para proteger su historial no se puede cambiar nivel, grado, modo de evaluación ni talleres. Sí puedes cambiar nombre, docente, capacidad o desactivarlo.</span>
          </div>
        )}
        <div className="form-grid">
          <Field label="Nombre del grupo *" hint="Ej. 1° A, Maternal B, Taller de panadería.">
            <input className="input" value={nombre} onChange={(e) => setNombre(e.target.value)} maxLength={40} placeholder="Ej. 1° A" autoFocus />
          </Field>
          <Field label="Docente responsable" hint="Puedes asignarlo ahora o después. Pueden ser responsables docentes, subdirección o dirección. Para una suplencia temporal usa el botón Cobertura del grupo.">
            <select className="select" value={teacherId} onChange={(e) => setTeacherId(e.target.value)}>
              <option value="">Sin asignar</option>
              {teacherOptions.map((t) => (
                <option key={t.id} value={t.id}>{t.nombre} · {ROL_LABEL[t.rol]}{!t.activo ? ' (inactivo)' : ''}</option>
              ))}
            </select>
          </Field>
          <Field label="Nivel educativo">
            <select className="select" value={nivel} onChange={(e) => chooseNivel(e.target.value)} disabled={lockedStructure || levels.length <= 1}>
              {levels.map((l) => <option key={l} value={l}>{nivelNombre(l)}</option>)}
            </select>
          </Field>
          <Field label="Grado">
            <select className="select" value={grado} onChange={(e) => setGrado(Number(e.target.value))} disabled={lockedStructure || grados.length <= 1}>
              {grados.map((g) => <option key={g} value={g}>{g === 0 ? (nivel === 'formacion_trabajo' ? 'Formación para el Trabajo' : 'Inicial (sin grado)') : `${g}°`}</option>)}
            </select>
          </Field>
        </div>

        <div>
          <div className="field-label mb-2">Modelo de evaluación</div>
          {modesDisponibles.length === 1 ? (
            <div className="callout callout-info">
              <GraduationCap size={18} />
              <span><strong>{modesDisponibles[0].nombre}.</strong> {modesDisponibles[0].descripcion}</span>
            </div>
          ) : (
            <div className="choice-grid">
              {modesDisponibles.map((m) => (
                <button type="button" key={m.id} className={cx('choice-card', evalMode === m.id && 'selected')} onClick={() => !lockedStructure && setEvalMode(m.id)} disabled={lockedStructure}>
                  <strong>{m.nombre}</strong>
                  <span>{m.descripcion}</span>
                </button>
              ))}
            </div>
          )}
          {lockedStructure && <div className="hint mt-1">El modo de evaluación está bloqueado porque el grupo ya tiene alumnos.</div>}
        </div>

        {esCam && (
          <div>
            <div className="field-label mb-1">Talleres de Formación para la Vida y el Trabajo</div>
            <div className="hint mb-2">
              {nivel === 'formacion_trabajo'
                ? 'En este nivel los talleres son los rubros evaluables. Si no agregas ninguno se usará “Formación para la Vida y el Trabajo”.'
                : 'Opcional: agrega talleres para evaluarlos de forma cualitativa junto con los campos formativos.'}
            </div>
            {talleres.map((t, i) => (
              <div className="row" key={i} style={{ marginBottom: 7 }}>
                <input
                  className="input"
                  value={t}
                  placeholder="Ej. Panadería, Huerto, Carpintería…"
                  maxLength={70}
                  disabled={lockedGrades}
                  onChange={(e) => setTalleres((xs) => xs.map((x, j) => (j === i ? e.target.value : x)))}
                />
                <button type="button" className="btn btn-secondary btn-icon" onClick={() => setTalleres((xs) => xs.filter((_, j) => j !== i))} disabled={lockedGrades} aria-label="Quitar taller" title="Quitar taller">
                  <Trash2 size={15} />
                </button>
              </div>
            ))}
            <button type="button" className="btn btn-soft btn-sm" onClick={() => setTalleres((xs) => [...xs, ''])} disabled={lockedGrades || talleres.length >= 12}>
              <Plus size={14} /> Agregar taller
            </button>
          </div>
        )}

        <div className="form-grid">
          <Field label="Capacidad del aula" hint="Referencia para cuidar la proporción alumnos/docente (1 a 100).">
            <input className="input" type="number" min={1} max={100} value={capacidad} onChange={(e) => setCapacidad(Math.max(1, Math.min(100, Number(e.target.value) || 30)))} />
          </Field>
          <Field label="Estado">
            <label className="checkbox-row" style={{ marginTop: 8 }}>
              <input type="checkbox" checked={activo} onChange={(e) => setActivo(e.target.checked)} />
              <span>Grupo activo (admite alumnos, asistencia y calificaciones)</span>
            </label>
          </Field>
        </div>

        <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
          <div className="field-label" style={{ marginBottom: 8 }}>Vista previa de rubros evaluables</div>
          {!preview ? (
            <div className="small muted"><Spinner size={14} /> Calculando…</div>
          ) : previewItems.length === 0 ? (
            <div className="small muted">Sin rubros para esta configuración.</div>
          ) : (
            <div className="stack" style={{ gap: 9 }}>
              {fieldsInPreview.map((campo) => (
                <div key={campo}>
                  <div className="tiny muted strong" style={{ marginBottom: 4 }}>{campoNombre(campo)}</div>
                  <div className="row row-wrap" style={{ gap: 6 }}>
                    {previewItems.filter((i) => i.campo === campo).map((i) => (
                      <span key={i.clave} className="badge badge-gray">{i.nombre}</span>
                    ))}
                  </div>
                </div>
              ))}
              <div className="hint">
                {preview.limites
                  ? `Escala numérica: ${preview.limites.min} a ${preview.limites.max}, números enteros.`
                  : 'Evaluación cualitativa: Requiere apoyo, En proceso, Logrado y Destacado, con observaciones.'}
              </div>
            </div>
          )}
        </div>
      </form>
    </Modal>
  );
}

function campoNombre(campo: string): string {
  switch (campo) {
    case 'lenguajes': return 'Lenguajes';
    case 'saberes': return 'Saberes y Pensamiento Científico';
    case 'etica': return 'Ética, Naturaleza y Sociedades';
    case 'humano': return 'De lo Humano y lo Comunitario';
    case 'taller': return 'Formación para la Vida y el Trabajo';
    default: return campo;
  }
}
