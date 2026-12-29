// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import {
  Archive,
  ArrowRight,
  CalendarRange,
  CheckCircle2,
  ChevronRight,
  GraduationCap,
  Info,
  RefreshCw,
  Repeat2,
  ShieldCheck,
  UserCheck,
  UserMinus,
  UsersRound,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type {
  CloseClassroomPreview,
  CloseCycleRequest,
  CloseCycleResponse,
  ClosePreview,
  DestinoCierre,
  NewCycleInfo,
} from '../types';
import { Avatar, ConfirmModal, EmptyState, Field, LoadingBlock, Msg, PageHead, Spinner, cx } from '../components/ui';
import { fmtBytes, fmtDateTime, nivelNombre } from '../utils';

const DESTINO_LABEL: Record<DestinoCierre, string> = {
  promover: 'Promover',
  repetir: 'Continuar / repetir',
  egresar: 'Egresar y archivar',
};

function destinoOpcion(d: DestinoCierre, c: CloseClassroomPreview): string {
  if (d === 'promover' && c.next) return `Promover a ${c.next.label}`;
  if (d === 'repetir') return `Continuar / repetir en ${c.grado > 0 ? `${c.grado}°` : nivelNombre(c.nivel)}`;
  return c.next ? 'Egresar / no continúa (archivar)' : 'Egresar y archivar';
}

function DestinoIcon({ destino }: { destino: DestinoCierre }) {
  if (destino === 'promover') return <UserCheck size={14} />;
  if (destino === 'repetir') return <Repeat2 size={14} />;
  return <UserMinus size={14} />;
}

export function CycleClosePage() {
  const { session, refreshSession } = useAuth();
  const toast = useToast();
  const navigate = useNavigate();
  const [preview, setPreview] = useState<ClosePreview | null>(null);
  const [newCycle, setNewCycle] = useState<NewCycleInfo | null>(null);
  const [decisions, setDecisions] = useState<Record<number, DestinoCierre>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [closing, setClosing] = useState(false);
  const [result, setResult] = useState<CloseCycleResponse | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const p = await api<ClosePreview>('/api/cycle/close/preview');
      setPreview(p);
      setNewCycle(JSON.parse(JSON.stringify(p.next_cycle)) as NewCycleInfo);
      const d: Record<number, DestinoCierre> = {};
      for (const c of p.classrooms) for (const s of c.students) d[s.id] = c.default_destino;
      setDecisions(d);
      setConfirmed(false);
      setResult(null);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const counts = useMemo(() => {
    const c = { promover: 0, repetir: 0, egresar: 0 };
    if (!preview) return c;
    for (const cl of preview.classrooms) for (const s of cl.students) c[decisions[s.id] ?? cl.default_destino]++;
    return c;
  }, [preview, decisions]);

  const modified = useMemo(() => {
    if (!preview) return false;
    for (const c of preview.classrooms) for (const s of c.students) if ((decisions[s.id] ?? c.default_destino) !== c.default_destino) return true;
    return false;
  }, [preview, decisions]);

  const setStudent = (id: number, destino: DestinoCierre) => {
    setDecisions((d) => ({ ...d, [id]: destino }));
    setConfirmed(false);
  };

  const setClassroom = (c: CloseClassroomPreview, destino: DestinoCierre) => {
    if (!c.allowed_destinos.includes(destino)) return;
    setDecisions((d) => {
      const next = { ...d };
      for (const s of c.students) next[s.id] = destino;
      return next;
    });
    setConfirmed(false);
  };

  const resetAll = () => {
    if (!preview) return;
    const d: Record<number, DestinoCierre> = {};
    for (const c of preview.classrooms) for (const s of c.students) d[s.id] = c.default_destino;
    setDecisions(d);
    setNewCycle(JSON.parse(JSON.stringify(preview.next_cycle)));
    setConfirmed(false);
  };

  const clientError = useMemo(() => {
    if (!newCycle) return 'Cargando…';
    if (!/^\d{4}-\d{4}$/.test(newCycle.ciclo_escolar.trim())) return 'El ciclo escolar debe tener el formato 2027-2028.';
    if (!newCycle.fecha_inicio || !newCycle.fecha_fin) return 'Indica las fechas de inicio y fin del ciclo nuevo.';
    if (newCycle.fecha_inicio >= newCycle.fecha_fin) return 'La fecha de inicio debe ser anterior a la de fin.';
    for (const p of newCycle.periods) {
      if (!p.nombre.trim() || !p.inicio || !p.fin) return `Completa el ${p.nombre || `periodo ${p.numero}`}.`;
      if (p.inicio > p.fin) return `El ${p.nombre} termina antes de iniciar.`;
    }
    return null;
  }, [newCycle]);

  const askClose = () => {
    if (clientError) {
      toast.error(clientError);
      return;
    }
    if (!confirmed) {
      toast.error('Marca la casilla de confirmación para continuar.');
      return;
    }
    setConfirmOpen(true);
  };

  const doClose = async () => {
    if (!preview || !newCycle) return;
    setClosing(true);
    try {
      const decisiones = preview.classrooms.flatMap((c) =>
        c.students.map((s) => {
          const destino = decisions[s.id] ?? c.default_destino;
          return {
            student_id: s.id,
            classroom_id: c.id,
            destino,
            motivo: destino === 'egresar' ? (c.next ? 'Egreso voluntario / no continúa en el plantel' : 'Egreso / fin de estudios en el plantel') : null,
          };
        }),
      );
      const body: CloseCycleRequest = { new_cycle: newCycle, decisiones };
      const r = await api<CloseCycleResponse>('/api/cycle/close', { method: 'POST', body });
      setConfirmOpen(false);
      setResult(r);
      await refreshSession();
      toast.success(`Ciclo ${r.new_cycle} iniciado. Se archivaron ${r.archived} alumno(s) egresado(s).`);
      window.scrollTo({ top: 0, behavior: 'smooth' });
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setClosing(false);
    }
  };

  if (loading) {
    return <div className="page"><div className="card"><LoadingBlock label="Preparando el cierre de ciclo…" /></div></div>;
  }
  if (error || !preview) {
    return (
      <div className="page">
        <PageHead title="Cierre de ciclo y reinscripción" />
        <div className="card">
          <EmptyState icon={<CalendarRange size={27} />} title="No se pudo preparar el cierre" text={error ?? 'Intenta de nuevo.'} action={<button type="button" className="btn btn-primary" onClick={() => void load()}><RefreshCw size={15} /> Reintentar</button>} />
        </div>
      </div>
    );
  }

  if (result) {
    return (
      <div className="page">
        <PageHead title="Cierre de ciclo completado" subtitle={`El plantel ya trabaja en el ciclo ${result.new_cycle}.`} />
        <div className="card card-pad mb-2">
          <div className="row" style={{ alignItems: 'flex-start', gap: 14 }}>
            <div className="report-icon" style={{ background: 'var(--mint-bg)', color: 'var(--mint-fg)', width: 48, height: 48 }}><CheckCircle2 size={24} /></div>
            <div style={{ flex: 1, minWidth: 240 }}>
              <h2 style={{ fontSize: 22, letterSpacing: '-0.02em' }}>Ciclo {result.previous_cycle} cerrado</h2>
              <p className="muted" style={{ marginTop: 4 }}>{result.mensaje}</p>
            </div>
          </div>
          <div className="stat-mini-grid mt-3">
            <div className="stat-mini"><span>Promovidos</span><b>{result.promoted}</b><div className="tiny muted">Pasaron al siguiente grado o nivel</div></div>
            <div className="stat-mini"><span>Continuidad / repetición</span><b>{result.repeating}</b><div className="tiny muted">Mismo grado o nivel</div></div>
            <div className="stat-mini"><span>Egresados archivados</span><b>{result.archived}</b><div className="tiny muted">Fuera de la base activa</div></div>
            <div className="stat-mini"><span>Aulas nuevas</span><b>{result.new_classrooms}</b><div className="tiny muted">Ciclo {result.new_cycle}</div></div>
          </div>
          <div className="grid grid-2 mt-3" style={{ alignItems: 'stretch' }}>
            <div className="callout callout-info">
              <ShieldCheck size={18} />
              <div>
                <strong>Respaldo previo al cierre:</strong> <code>{result.backup_filename}</code>. Incluye la base completa antes de archivar y limpiar. Se conserva en la carpeta de respaldos.
              </div>
            </div>
            {result.archive ? (
              <div className="callout callout-success">
                <Archive size={18} />
                <div>
                  <strong>Archivo cifrado externo:</strong> <code>{result.archive.filename}</code> ({fmtBytes(result.archive.size_bytes)}, {result.archive.students_count} alumno(s)). No forma parte de la base activa; se abre solo desde el visor cuando se consulta.
                </div>
              </div>
            ) : (
              <div className="callout callout-info">
                <Info size={18} />
                <div>No hubo alumnos egresados en este cierre, por lo que no se generó archivo externo.</div>
              </div>
            )}
          </div>
          <div className="row row-wrap mt-3">
            <Link className="btn btn-primary" to="/grupos"><UsersRound size={16} /> Revisar grupos del ciclo <ArrowRight size={15} /></Link>
            {result.archive && <Link className="btn btn-secondary" to="/archivo"><Archive size={16} /> Abrir archivo escolar</Link>}
            <button type="button" className="btn btn-ghost" onClick={() => void load()}><RefreshCw size={15} /> Preparar otro cierre</button>
          </div>
        </div>
        <div className="callout callout-warn">
          <Info size={18} />
          <span>Los alumnos promovidos o en continuidad ya tienen una inscripción en el ciclo {result.new_cycle}. Revisa en <strong>Grupos</strong> que cada aula tenga docente asignado y, en <strong>Alumnos</strong>, da de alta a los nuevos ingresos. Los alumnos egresados ya no aparecen en las listas activas; su expediente está en el archivo escolar.</span>
        </div>
      </div>
    );
  }

  return (
    <div className="page">
      <PageHead
        title="Cierre de ciclo y reinscripción"
        subtitle={`Cierra el ciclo ${preview.current_cycle}, genera las aulas e inscripciones de ${preview.next_cycle.ciclo_escolar} y archiva a los alumnos que egresan.`}
        actions={<button type="button" className="btn btn-secondary" onClick={() => void load()}><RefreshCw size={15} /> Recargar</button>}
      />

      {preview.total_students === 0 ? (
        <div className="card">
          <EmptyState
            icon={<GraduationCap size={27} />}
            title="No hay alumnos activos en el ciclo actual"
            text="Para cerrar un ciclo debe existir al menos un alumno activo en grupos activos del ciclo. Si ya no hay alumnos, puedes archivar manualmente o revisar la configuración."
            action={<Link to="/grupos" className="btn btn-primary">Ir a Grupos</Link>}
          />
        </div>
      ) : (
        <>
          <div className="callout callout-warn mb-2">
            <Info size={18} />
            <div>
              <strong>Antes de cerrar:</strong> revisa el destino de cada alumno. Los que <strong>egresan</strong> se guardan en un archivo
              cifrado externo (<code>.aulamxarch</code>) y se eliminan de la base activa; los que <strong>promueven</strong> o
              <strong> continúan</strong> conservan su expediente y reciben una inscripción nueva. Se crea automáticamente un respaldo
              completo <code>previo_cierre</code>. La operación no se puede deshacer desde la aplicación (solo restaurando un respaldo).
            </div>
          </div>

          <div className="dash-grid">
            <div className="stack">
              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">1. Ciclo escolar nuevo</div>
                    <div className="card-sub">Sugerido a partir del ciclo actual. Ajusta las fechas al calendario de tu escuela.</div>
                  </div>
                  <span className="badge badge-green"><CalendarRange size={12} /> {preview.current_cycle} → {newCycle?.ciclo_escolar}</span>
                </div>
                {newCycle && (
                  <>
                    <div className="form-grid form-grid-3">
                      <Field label="Ciclo escolar *">
                        <input className="input" value={newCycle.ciclo_escolar} onChange={(e) => { setNewCycle({ ...newCycle, ciclo_escolar: e.target.value }); setConfirmed(false); }} placeholder="2027-2028" />
                      </Field>
                      <Field label="Inicio de clases *">
                        <input className="input" type="date" value={newCycle.fecha_inicio} onChange={(e) => { setNewCycle({ ...newCycle, fecha_inicio: e.target.value }); setConfirmed(false); }} />
                      </Field>
                      <Field label="Fin del ciclo *">
                        <input className="input" type="date" value={newCycle.fecha_fin} onChange={(e) => { setNewCycle({ ...newCycle, fecha_fin: e.target.value }); setConfirmed(false); }} />
                      </Field>
                    </div>
                    <div className="mt-2">
                      {newCycle.periods.map((p) => (
                        <div className="period-row" key={p.numero}>
                          <Field label={`Nombre del periodo ${p.numero}`}>
                            <input className="input" value={p.nombre} onChange={(e) => setNewCycle({ ...newCycle, periods: newCycle.periods.map((x) => x.numero === p.numero ? { ...x, nombre: e.target.value } : x) })} />
                          </Field>
                          <Field label="Inicio">
                            <input className="input" type="date" value={p.inicio} onChange={(e) => setNewCycle({ ...newCycle, periods: newCycle.periods.map((x) => x.numero === p.numero ? { ...x, inicio: e.target.value } : x) })} />
                          </Field>
                          <Field label="Fin">
                            <input className="input" type="date" value={p.fin} onChange={(e) => setNewCycle({ ...newCycle, periods: newCycle.periods.map((x) => x.numero === p.numero ? { ...x, fin: e.target.value } : x) })} />
                          </Field>
                        </div>
                      ))}
                    </div>
                    {clientError && <div className="mt-2"><Msg kind="error">{clientError}</Msg></div>}
                  </>
                )}
              </div>

              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">2. Destino de los alumnos por grupo</div>
                    <div className="card-sub">Revisa cada alumno. Puedes aplicar una decisión a todo el grupo y ajustar casos individuales.</div>
                  </div>
                  {modified && <button type="button" className="btn btn-secondary btn-sm" onClick={resetAll}>Restablecer sugerencias</button>}
                </div>
                <div className="stack">
                  {preview.classrooms.map((c) => (
                    <div key={c.id} className="card card-pad" style={{ boxShadow: 'none', background: 'var(--surface-2)' }}>
                      <div className="spread" style={{ alignItems: 'flex-start', flexWrap: 'wrap', gap: 10 }}>
                        <div>
                          <strong style={{ fontSize: 16 }}>{c.nombre}</strong>
                          <div className="small muted">{nivelNombre(c.nivel)} · {c.grado > 0 ? `${c.grado}°` : 'Sin grado'} · {c.teacher_name ?? 'Sin docente asignado'} · {c.students.length} alumno(s)</div>
                          <div className="tiny muted" style={{ marginTop: 3 }}>
                            {c.next ? <>Siguiente paso dentro del plantel: <strong>{c.next.label}</strong>.</> : c.allowed_destinos.includes('promover') ? 'Sin siguiente grado.' : preview.tipo_plantel === 'cam' ? 'No hay siguiente nivel configurado; por defecto se sugiere continuidad en el mismo grado/nivel.' : 'Grado terminal: por defecto los alumnos egresan y se archivan.'}
                          </div>
                        </div>
                        {c.students.length > 0 && (
                          <div className="segmented soft" role="group" aria-label={`Aplicar a todo ${c.nombre}`}>
                            {c.allowed_destinos.map((d) => (
                              <button key={d} type="button" className="seg-btn" onClick={() => setClassroom(c, d)} title={`Aplicar «${destinoOpcion(d, c)}» a todo el grupo`}>
                                <DestinoIcon destino={d} /> {DESTINO_LABEL[d]}
                              </button>
                            ))}
                          </div>
                        )}
                      </div>
                      {c.students.length === 0 ? (
                        <div className="small muted" style={{ marginTop: 10 }}>Sin alumnos activos en este grupo.</div>
                      ) : (
                        <div className="stack mt-2" style={{ gap: 7 }}>
                          {c.students.map((s) => {
                            const destino = decisions[s.id] ?? c.default_destino;
                            return (
                              <div key={s.id} className="row" style={{ gap: 10, flexWrap: 'wrap', padding: '7px 9px', background: 'var(--surface)', border: '1px solid var(--border)', borderRadius: 11 }}>
                                <Avatar name={s.nombre_completo} size="sm" />
                                <div style={{ flex: '1 1 190px', minWidth: 0 }}>
                                  <strong style={{ display: 'block', fontSize: 13.6, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{s.nombre_completo}</strong>
                                  <span className="tiny muted">{s.curp ?? 'Sin CURP'}</span>
                                </div>
                                <span className={cx('badge', destino === 'promover' ? 'badge-green' : destino === 'repetir' ? 'badge-teal' : 'badge-amber')}>
                                  <DestinoIcon destino={destino} /> {destino === 'promover' ? (c.next?.label ?? 'Promover') : destino === 'repetir' ? 'Continúa' : 'Se archiva'}
                                </span>
                                <select
                                  className="select select-sm"
                                  style={{ maxWidth: 270 }}
                                  value={destino}
                                  onChange={(e) => setStudent(s.id, e.target.value as DestinoCierre)}
                                  aria-label={`Destino de ${s.nombre_completo}`}
                                >
                                  {c.allowed_destinos.map((d) => <option key={d} value={d}>{destinoOpcion(d, c)}</option>)}
                                </select>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              </div>
            </div>

            <div className="stack" style={{ position: 'sticky', top: 18 }}>
              <div className="card card-pad">
                <div className="card-title">3. Resumen del cierre</div>
                <div className="card-sub mb-2">Ciclo {preview.current_cycle} → {newCycle?.ciclo_escolar}</div>
                <div className="stack" style={{ gap: 8 }}>
                  <div className="row" style={{ justifyContent: 'space-between' }}><span><span className="badge badge-green"><UserCheck size={12} /> Promovidos</span></span><strong>{counts.promover}</strong></div>
                  <div className="row" style={{ justifyContent: 'space-between' }}><span><span className="badge badge-teal"><Repeat2 size={12} /> Continúan / repiten</span></span><strong>{counts.repetir}</strong></div>
                  <div className="row" style={{ justifyContent: 'space-between' }}><span><span className="badge badge-amber"><UserMinus size={12} /> Egresan y se archivan</span></span><strong>{counts.egresar}</strong></div>
                  <div style={{ borderTop: '1px solid var(--border)', margin: '4px 0' }} />
                  <div className="row" style={{ justifyContent: 'space-between' }}><span className="muted small">Total de alumnos</span><strong>{preview.total_students}</strong></div>
                  <div className="row" style={{ justifyContent: 'space-between' }}><span className="muted small">Archivos nuevos a generar</span><strong>{counts.egresar > 0 ? 1 : 0}</strong></div>
                </div>
                <div className="callout callout-info mt-2">
                  <ShieldCheck size={18} />
                  <div>
                    {counts.egresar > 0
                      ? <>Se creará un archivo cifrado con <strong>{counts.egresar}</strong> expediente(s) y se eliminarán de la base activa. El archivo se copiará también a la carpeta de respaldos.</>
                      : 'No se archivará ningún alumno en este cierre; solo se crearán las aulas e inscripciones del ciclo nuevo.'}
                  </div>
                </div>
                <label className="checkbox-row mt-2">
                  <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} disabled={closing} />
                  <span className="small">
                    Confirmo que revisé el destino de los <strong>{preview.total_students}</strong> alumnos y que el ciclo nuevo y sus periodos son correctos. Entiendo que el cierre no se puede deshacer desde la aplicación.
                  </span>
                </label>
                <button type="button" className="btn btn-primary btn-block btn-lg mt-2" onClick={askClose} disabled={closing || !!clientError || !confirmed}>
                  {closing ? <Spinner size={17} /> : <GraduationCap size={18} />} Cerrar ciclo y generar reinscripción
                </button>
                <div className="hint mt-1">Se pedirá una confirmación final. Si algo falla, no se aplica ningún cambio.</div>
              </div>
              <div className="card card-pad">
                <div className="card-title" style={{ fontSize: 14 }}>¿Qué pasa con cada alumno?</div>
                <div className="stack small muted mt-2" style={{ gap: 8 }}>
                  <div><strong style={{ color: 'var(--text)' }}>Promover:</strong> se crea un aula del siguiente grado o nivel (en CAM puede cruzar de preescolar a primaria, etc.) y se le inscribe ahí.</div>
                  <div><strong style={{ color: 'var(--text)' }}>Continuar / repetir:</strong> se crea un aula del mismo grado/nivel en el ciclo nuevo y se le reinscribe.</div>
                  <div><strong style={{ color: 'var(--text)' }}>Egresar:</strong> su expediente completo (datos, calificaciones, observaciones, asistencias y PCA) pasa al archivo cifrado y se elimina de la base activa. Podrás consultarlo en <strong>Archivo escolar</strong>.</div>
                </div>
              </div>
            </div>
          </div>
        </>
      )}

      <ConfirmModal
        open={confirmOpen}
        title="Confirmar cierre de ciclo"
        confirmLabel={`Cerrar ${preview.current_cycle} e iniciar ${newCycle?.ciclo_escolar ?? ''}`}
        busy={closing}
        onClose={() => { if (!closing) setConfirmOpen(false); }}
        onConfirm={() => void doClose()}
      >
        <p>Vas a cerrar el ciclo <strong>{preview.current_cycle}</strong> y comenzar <strong>{newCycle?.ciclo_escolar}</strong>.</p>
        <ul style={{ margin: 0, paddingLeft: 18 }}>
          <li><strong>{counts.promover}</strong> alumno(s) promovido(s).</li>
          <li><strong>{counts.repetir}</strong> alumno(s) en continuidad o repetición.</li>
          <li><strong>{counts.egresar}</strong> alumno(s) egresado(s) que se archivarán y saldrán de la base activa.</li>
        </ul>
        <div className="callout callout-warn">
          <Info size={18} />
          <span>Se creará un respaldo previo y, si hay egresados, un archivo cifrado externo. Las aulas del ciclo actual quedarán inactivas. Esta acción no se puede deshacer desde la app.</span>
        </div>
      </ConfirmModal>
    </div>
  );
}
