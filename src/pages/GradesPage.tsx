// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  AlertTriangle,
  BarChart3,
  BookOpenCheck,
  CheckCircle2,
  FileText,
  Info,
  MessageSquareText,
  RotateCcw,
  Save,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type { Classroom, GradeCell, GradesResponse, Item, NivelLogro, Period, StudentGrades } from '../types';
import { Avatar, EmptyState, Field, LoadingBlock, Modal, Msg, PageHead, Spinner, cx } from '../components/ui';
import { NIVELES, classroomDisplayName, currentPeriodo, evalModeLabel } from '../utils';

function avgFor(items: Item[], celdas: GradeCell[], esCual: boolean): string {
  const relevant = celdas.filter((c, i) => items[i]?.acreditable);
  if (esCual) {
    const vals = relevant.filter((c) => c.nivel);
    if (vals.length === 0) return '—';
    const logro = vals.filter((c) => c.nivel === 'logrado' || c.nivel === 'destacado').length;
    return `${Math.round((logro / vals.length) * 100)}%`;
  }
  const nums = relevant.filter((c) => c.calificacion !== null).map((c) => c.calificacion as number);
  if (nums.length === 0) return '—';
  return (nums.reduce((a, b) => a + b, 0) / nums.length).toFixed(1);
}

function numericClass(v: number | null, min: number): string {
  if (v === null) return '';
  if (v < min) return 'g-low';
  if (v < 8) return 'g-mid';
  return 'g-high';
}

export function GradesPage() {
  const { session } = useAuth();
  const toast = useToast();
  const [classrooms, setClassrooms] = useState<Classroom[]>([]);
  const [classroomId, setClassroomId] = useState<number | null>(null);
  const [periodo, setPeriodo] = useState(() => currentPeriodo(session!.periods));
  const [resp, setResp] = useState<GradesResponse | null>(null);
  const [editing, setEditing] = useState<StudentGrades[]>([]);
  const [initialJson, setInitialJson] = useState('');
  const [loading, setLoading] = useState(true);
  const [loadingList, setLoadingList] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [obsStudent, setObsStudent] = useState<StudentGrades | null>(null);
  const [obsDraft, setObsDraft] = useState<Record<number, string>>({});
  const [obsSaving, setObsSaving] = useState(false);

  useEffect(() => {
    (async () => {
      try {
        const cs = (await api<Classroom[]>('/api/classrooms')).filter((c) => c.activo);
        setClassrooms(cs);
        if (cs.length) setClassroomId(cs[0].id);
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setLoadingList(false);
      }
    })();
  }, []);

  const load = useCallback(async (cid: number, p: number) => {
    setLoading(true);
    setError(null);
    try {
      const r = await api<GradesResponse>(`/api/classrooms/${cid}/grades?periodo=${p}`);
      setResp(r);
      const copy = JSON.parse(JSON.stringify(r.estudiantes)) as StudentGrades[];
      setEditing(copy);
      setInitialJson(JSON.stringify(copy));
    } catch (e) {
      setError((e as Error).message);
      setResp(null);
      setEditing([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (classroomId !== null) void load(classroomId, periodo);
  }, [classroomId, periodo, load]);

  const dirty = useMemo(() => JSON.stringify(editing) !== initialJson, [editing, initialJson]);
  const selectedClassroom = classrooms.find((c) => c.id === classroomId) ?? null;
  const limits = resp?.limites ?? null;
  const esCual = resp?.es_cualitativo ?? false;
  const items = resp?.items ?? [];

  // Aviso al salir con cambios sin guardar.
  useEffect(() => {
    if (!dirty) return;
    const handler = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = '';
    };
    window.addEventListener('beforeunload', handler);
    return () => window.removeEventListener('beforeunload', handler);
  }, [dirty]);

  const updateCell = (studentId: number, itemId: number, patch: Partial<GradeCell>) => {
    setEditing((prev) =>
      prev.map((sg) =>
        sg.student.id === studentId
          ? { ...sg, celdas: sg.celdas.map((c) => (c.item_id === itemId ? { ...c, ...patch } : c)) }
          : sg,
      ),
    );
  };

  const buildRows = (source: StudentGrades[], overrideObs?: { studentId: number; draft: Record<number, string> }) => {
    const filas: { student_id: number; item_id: number; calificacion: number | null; nivel: string | null; observacion: string }[] = [];
    for (const sg of source) {
      for (const c of sg.celdas) {
        const obs = overrideObs && overrideObs.studentId === sg.student.id ? (overrideObs.draft[c.item_id] ?? '') : c.observacion;
        filas.push({
          student_id: sg.student.id,
          item_id: c.item_id,
          calificacion: c.calificacion,
          nivel: c.nivel,
          observacion: obs,
        });
      }
    }
    return filas;
  };

  const save = async () => {
    if (!resp || classroomId === null) return;
    setSaving(true);
    try {
      const r = await api<GradesResponse>(`/api/classrooms/${classroomId}/grades`, {
        method: 'PUT',
        body: { periodo, filas: buildRows(editing) },
      });
      setResp(r);
      const copy = JSON.parse(JSON.stringify(r.estudiantes)) as StudentGrades[];
      setEditing(copy);
      setInitialJson(JSON.stringify(copy));
      toast.success('Calificaciones guardadas.');
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setSaving(false);
    }
  };

  const discard = () => {
    setEditing(JSON.parse(initialJson) as StudentGrades[]);
  };

  const openObs = (sg: StudentGrades) => {
    const draft: Record<number, string> = {};
    for (const c of sg.celdas) draft[c.item_id] = c.observacion ?? '';
    setObsDraft(draft);
    setObsStudent(sg);
  };

  const saveObs = async () => {
    if (!resp || classroomId === null || !obsStudent) return;
    setObsSaving(true);
    try {
      const r = await api<GradesResponse>(`/api/classrooms/${classroomId}/grades`, {
        method: 'PUT',
        body: { periodo, filas: buildRows(editing, { studentId: obsStudent.student.id, draft: obsDraft }) },
      });
      setResp(r);
      const copy = JSON.parse(JSON.stringify(r.estudiantes)) as StudentGrades[];
      setEditing(copy);
      setInitialJson(JSON.stringify(copy));
      setObsStudent(null);
      toast.success('Observaciones guardadas junto con las calificaciones pendientes.');
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setObsSaving(false);
    }
  };

  const outOfRange = useMemo(() => {
    if (!limits || esCual) return 0;
    let n = 0;
    for (const sg of editing) for (const c of sg.celdas) if (c.calificacion !== null && (c.calificacion < limits.min || c.calificacion > limits.max)) n++;
    return n;
  }, [editing, limits, esCual]);

  if (loadingList) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando grupos…" /></div></div>;
  }

  return (
    <div className="page">
      <PageHead
        title="Calificaciones"
        subtitle="Captura por periodo conforme al modelo de evaluación del plantel. Los cambios se guardan por grupo y periodo; las observaciones se registran por alumno."
        actions={
          resp && classroomId !== null ? (
            <>
              <Link className="btn btn-secondary" to={`/grupos/${classroomId}/analitica?periodo=${periodo}`}><BarChart3 size={16} /> Análisis del grupo</Link>
              <Link className="btn btn-soft" to="/reportes"><FileText size={16} /> Reportes</Link>
            </>
          ) : undefined
        }
      />

      {classrooms.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<BookOpenCheck size={27} />}
            title="No hay grupos activos"
            text={['director', 'subdirector'].includes(session!.user.rol) ? 'Crea un grupo y asígnale docente para comenzar a capturar calificaciones.' : 'El director aún no te ha asignado un grupo activo.'}
            action={['director', 'subdirector'].includes(session!.user.rol) ? <Link className="btn btn-primary" to="/grupos">Ir a Grupos</Link> : undefined}
          />
        </div>
      ) : (
        <>
          <div className="grades-toolbar">
            <Field label="Grupo">
              <select className="select" value={classroomId ?? ''} onChange={(e) => setClassroomId(Number(e.target.value))}>
                {classrooms.map((c) => (
                  <option key={c.id} value={c.id}>{classroomDisplayName(c, session!.user.id)} · {c.students_count} alumno{c.students_count === 1 ? '' : 's'}</option>
                ))}
              </select>
            </Field>
            <Field label="Periodo de evaluación">
              <select className="select" value={periodo} onChange={(e) => setPeriodo(Number(e.target.value))}>
                {session!.periods.map((p) => <option key={p.numero} value={p.numero}>{p.nombre}</option>)}
              </select>
            </Field>
            <div style={{ flex: 1 }} />
            {resp && (
              <div className="row row-wrap" style={{ marginLeft: 'auto' }}>
                {dirty && <span className="badge badge-amber"><AlertTriangle size={12} /> Cambios sin guardar</span>}
                {dirty && (
                  <button type="button" className="btn btn-secondary" onClick={discard} disabled={saving}>
                    <RotateCcw size={15} /> Descartar
                  </button>
                )}
                <button type="button" className="btn btn-primary" onClick={() => void save()} disabled={saving || !dirty || outOfRange > 0}>
                  {saving ? <Spinner size={15} /> : <Save size={16} />} Guardar cambios
                </button>
              </div>
            )}
          </div>

          {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

          {loading && !resp && <div className="card"><LoadingBlock label="Cargando calificaciones…" /></div>}

          {resp && selectedClassroom && (
            <>
              <div className="callout callout-info mb-2">
                <Info size={18} />
                <div>
                  <strong>{selectedClassroom.nombre} · {evalModeLabel(selectedClassroom.eval_mode)}.</strong>{' '}
                  {esCual
                    ? 'Usa los niveles Requiere apoyo, En proceso, Logrado y Destacado. Las observaciones son parte esencial de la evaluación cualitativa.'
                    : `Escala numérica de ${limits?.min ?? 5} a ${limits?.max ?? 10} en números enteros; 6 es aprobatorio. ${resp.items.some((i) => !i.acreditable) ? 'Los rubros marcados como no acreditables no cuentan para promoción.' : ''}`}
                  {outOfRange > 0 && <span style={{ display: 'block', fontWeight: 700 }}>Hay {outOfRange} calificación(es) fuera de escala; corrígelas antes de guardar.</span>}
                </div>
              </div>

              {resp.estudiantes.length === 0 ? (
                <div className="card">
                  <EmptyState
                    icon={<BookOpenCheck size={27} />}
                    title="El grupo aún no tiene alumnos activos"
                    text="Da de alta a los alumnos en la sección Alumnos para comenzar a capturar calificaciones y observaciones."
                    action={<Link to="/alumnos" className="btn btn-primary">Ir a Alumnos</Link>}
                  />
                </div>
              ) : (
                <div className="grades-wrap">
                  <table className="grades-table">
                    <thead>
                      <tr>
                        <th className="col-name">Alumno(a)</th>
                        {items.map((it) => (
                          <th key={it.id} title={`${it.nombre}${it.acreditable ? '' : ' · No acreditable'}`}>
                            <span className="th-campo">{it.tipo === 'campo' ? 'Campo formativo' : it.tipo === 'taller' ? 'Taller' : campoEtiqueta(it.campo)}</span>
                            {it.nombre}
                            {it.tipo === 'campo' ? '' : ''}
                            {!it.acreditable && <span className="badge badge-gray" style={{ marginLeft: 4, fontSize: 9.5, padding: '1px 5px' }}>No acred.</span>}
                          </th>
                        ))}
                        <th className="col-avg">{esCual ? '% logro' : 'Prom.'}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {editing.map((sg) => {
                        const obsCount = sg.celdas.filter((c) => c.observacion.trim()).length;
                        return (
                          <tr key={sg.student.id}>
                            <td className="col-name">
                              <div className="student-name-cell">
                                <Avatar name={sg.student.nombre_completo} size="sm" />
                                <div className="nm">
                                  <strong title={sg.student.nombre_completo}>{sg.student.nombre_completo}</strong>
                                  <span>{sg.student.curp ?? 'Sin CURP'}</span>
                                </div>
                                <button
                                  type="button"
                                  className={cx('obs-btn', obsCount > 0 && 'has-obs')}
                                  onClick={() => openObs(sg)}
                                  title="Capturar observaciones y sugerencias sobre los aprendizajes"
                                >
                                  <MessageSquareText size={13} /> Obs.{obsCount > 0 ? ` (${obsCount})` : ''}
                                </button>
                              </div>
                            </td>
                            {sg.celdas.map((c) => {
                              const item = items.find((i) => i.id === c.item_id)!;
                              if (esCual) {
                                return (
                                  <td key={c.item_id}>
                                    <select
                                      className={cx('grade-select', c.nivel && `lv-${c.nivel}`)}
                                      value={c.nivel ?? ''}
                                      onChange={(e) => updateCell(sg.student.id, c.item_id, { nivel: (e.target.value || null) as NivelLogro | null })}
                                      aria-label={`${item.nombre} de ${sg.student.nombre_completo}`}
                                    >
                                      <option value="">—</option>
                                      {NIVELES.map((n) => <option key={n.id} value={n.id}>{n.label}</option>)}
                                    </select>
                                  </td>
                                );
                              }
                              const min = limits?.min ?? 5;
                              const max = limits?.max ?? 10;
                              return (
                                <td key={c.item_id}>
                                  <input
                                    className={cx('grade-input', numericClass(c.calificacion, min), c.calificacion !== null && (c.calificacion < min || c.calificacion > max) && 'g-low')}
                                    type="number"
                                    inputMode="numeric"
                                    min={min}
                                    max={max}
                                    step={1}
                                    value={c.calificacion ?? ''}
                                    placeholder="—"
                                    onChange={(e) => {
                                      const raw = e.target.value;
                                      if (raw === '') {
                                        updateCell(sg.student.id, c.item_id, { calificacion: null });
                                        return;
                                      }
                                      const n = Number(raw);
                                      if (!Number.isFinite(n)) return;
                                      updateCell(sg.student.id, c.item_id, { calificacion: Math.trunc(n) });
                                    }}
                                    aria-label={`${item.nombre} de ${sg.student.nombre_completo}`}
                                  />
                                </td>
                              );
                            })}
                            <td className="col-avg">{avgFor(items, sg.celdas, esCual)}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
              <div className="row row-wrap mt-2" style={{ gap: 14 }}>
                <span className="hint"><CheckCircle2 size={13} style={{ verticalAlign: -2 }} /> El promedio se calcula solo con rubros acreditables capturados.</span>
                {!esCual && <span className="hint">Verde: 8–10 · Ámbar: 6–7 · Rojo: debajo de 6 (o fuera de escala).</span>}
              </div>
            </>
          )}
        </>
      )}

      <Modal
        open={!!obsStudent}
        onClose={() => { if (!obsSaving) setObsStudent(null); }}
        title={`Observaciones · ${obsStudent?.student.nombre_completo ?? ''}`}
        subtitle="Observaciones y sugerencias sobre los aprendizajes para el periodo seleccionado"
        size="lg"
        dismissible={!obsSaving}
        footer={
          <>
            <button type="button" className="btn btn-secondary" onClick={() => setObsStudent(null)} disabled={obsSaving}>Cancelar</button>
            <button type="button" className="btn btn-primary" onClick={() => void saveObs()} disabled={obsSaving}>
              {obsSaving ? <Spinner size={15} /> : <Save size={16} />} Guardar observaciones
            </button>
          </>
        }
      >
        {obsStudent && resp && (
          <>
            <div className="hint mb-2">
              Describe avances, logros, áreas de oportunidad y sugerencias concretas para la familia. Al guardar se consolidan también las
              calificaciones pendientes de la tabla.
            </div>
            <div className="obs-modal-list">
              {resp.items.map((it) => {
                const cell = obsStudent.celdas.find((c) => c.item_id === it.id);
                const valor = esCual ? NIVELES.find((n) => n.id === cell?.nivel)?.label ?? 'Sin nivel' : cell?.calificacion !== null && cell?.calificacion !== undefined ? `Calificación: ${cell.calificacion}` : 'Sin calificación';
                const draftVal = obsDraft[it.id] ?? '';
                return (
                  <div className="obs-item" key={it.id}>
                    <div className="obs-item-head">
                      <div>
                        <strong>{it.nombre}</strong>
                        <span className="tiny muted" style={{ marginLeft: 8 }}>{campoEtiqueta(it.campo)}</span>
                      </div>
                      <span className={cx('badge', esCual ? 'badge-teal' : 'badge-gray')}>{valor}</span>
                    </div>
                    <textarea
                      className="textarea"
                      maxLength={2000}
                      value={draftVal}
                      placeholder={esCual ? 'Fortalezas, avances, apoyos que requiere y sugerencias para acompañar en casa…' : 'Observaciones y sugerencias sobre los aprendizajes (opcional)…'}
                      onChange={(e) => setObsDraft((d) => ({ ...d, [it.id]: e.target.value }))}
                    />
                    <div className="tiny muted right" style={{ marginTop: 3 }}>{draftVal.length}/2000</div>
                  </div>
                );
              })}
            </div>
          </>
        )}
      </Modal>
    </div>
  );
}

function campoEtiqueta(campo: string): string {
  switch (campo) {
    case 'lenguajes': return 'Lenguajes';
    case 'saberes': return 'Saberes y Pensamiento Científico';
    case 'etica': return 'Ética, Naturaleza y Sociedades';
    case 'humano': return 'De lo Humano y lo Comunitario';
    case 'taller': return 'Formación para la Vida y el Trabajo';
    default: return campo;
  }
}
