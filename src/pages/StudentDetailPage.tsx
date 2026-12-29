// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import {
  ArrowLeft,
  BookOpenCheck,
  Camera,
  CameraOff,
  FileDown,
  Pencil,
  Phone,
  Save,
  ShieldCheck,
  Trash2,
  UserMinus,
  UserRound,
} from 'lucide-react';
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { api, apiDownload } from '../api';
import { useAuth, useToast } from '../context';
import type { Pca, Student, StudentCard } from '../types';
import {
  Avatar,
  CameraCapture,
  ConfirmModal,
  EmptyState,
  Field,
  LoadingBlock,
  Msg,
  PageHead,
  Spinner,
  cx,
} from '../components/ui';
import { StudentFormModal } from '../components/StudentForm';
import { NIVELES, campoNombre, currentPeriodo, evalModeLabel, fmtDate, nivelLogroLabel, classroomDisplayName } from '../utils';

function overallMetrics(card: StudentCard): { text: string; label: string; detail: string } {
  const acreditables = card.items.filter((i) => i.acreditable);
  if (card.es_cualitativo) {
    let total = 0;
    let logro = 0;
    for (const p of card.periodos) {
      for (const c of p.celdas) {
        const item = card.items.find((i) => i.id === c.item_id);
        if (!item?.acreditable || !c.nivel) continue;
        total++;
        if (c.nivel === 'logrado' || c.nivel === 'destacado') logro++;
      }
    }
    return {
      text: total ? `${Math.round((logro / total) * 100)}%` : '—',
      label: '% de logro',
      detail: total ? `${logro} de ${total} evaluaciones en logrado o destacado` : 'Sin evaluaciones capturadas',
    };
  }
  const nums: number[] = [];
  for (const p of card.periodos) {
    for (const c of p.celdas) {
      const item = card.items.find((i) => i.id === c.item_id);
      if (item?.acreditable && c.calificacion !== null) nums.push(c.calificacion);
    }
  }
  return {
    text: nums.length ? (nums.reduce((a, b) => a + b, 0) / nums.length).toFixed(1) : '—',
    label: 'Promedio general',
    detail: nums.length ? `Calculado con ${acreditables.length} rubro(s) acreditable(s) y ${nums.length} calificaciones` : 'Sin calificaciones capturadas',
  };
}

function itemBarData(card: StudentCard) {
  return card.items.map((it) => {
    let sum = 0;
    let n = 0;
    let logro = 0;
    for (const p of card.periodos) {
      const c = p.celdas.find((x) => x.item_id === it.id);
      if (!c) continue;
      if (card.es_cualitativo) {
        if (c.nivel) {
          n++;
          if (c.nivel === 'logrado' || c.nivel === 'destacado') logro++;
        }
      } else if (c.calificacion !== null) {
        sum += c.calificacion;
        n++;
      }
    }
    return {
      name: it.nombre.length > 30 ? it.nombre.slice(0, 29) + '…' : it.nombre,
      full: it.nombre,
      valor: n ? (card.es_cualitativo ? Math.round((logro / n) * 100) : Number((sum / n).toFixed(1))) : 0,
      tiene: n > 0,
    };
  });
}

export function StudentDetailPage() {
  const { id } = useParams();
  const sid = Number(id);
  const { session } = useAuth();
  const toast = useToast();
  const navigate = useNavigate();
  const rol = session!.user.rol;
  const esSecretaria = rol === 'secretaria';
  const puedeDarBaja = rol === 'director' || rol === 'subdirector';
  const puedeGestionar = rol === 'director' || rol === 'subdirector' || rol === 'docente';
  const [card, setCard] = useState<StudentCard | null>(null);
  const [basico, setBasico] = useState<Student | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [editOpen, setEditOpen] = useState(false);
  const [bajaOpen, setBajaOpen] = useState(false);
  const [bajaMotivo, setBajaMotivo] = useState('');
  const [bajaBusy, setBajaBusy] = useState(false);
  const [pca, setPca] = useState<Pca | null>(null);
  const [pcaSaving, setPcaSaving] = useState(false);
  const [faceBusy, setFaceBusy] = useState(false);
  const [faceMsg, setFaceMsg] = useState<string | null>(null);
  const [deleteFaceOpen, setDeleteFaceOpen] = useState(false);
  const [boletaBusy, setBoletaBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      if (esSecretaria) {
        const s = await api<Student>(`/api/students/${sid}`);
        setBasico(s);
        setCard(null);
      } else {
        const c = await api<StudentCard>(`/api/students/${sid}/card`);
        setCard(c);
        setBasico(c.student);
        setPca(c.pca ?? { student_id: c.student.id, ciclo_escolar: session!.school.ciclo_escolar, diagnostico: '', apoyos: '', ajustes: '', metas: '' });
      }
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, [sid, esSecretaria, session]);

  useEffect(() => {
    if (Number.isFinite(sid)) void load();
  }, [sid, load]);

  const esCam = session!.school.tipo_plantel === 'cam';
  const metrics = useMemo(() => (card ? overallMetrics(card) : null), [card]);
  const barData = useMemo(() => (card ? itemBarData(card) : []), [card]);
  const hasPcaContent = !!(pca && (pca.diagnostico.trim() || pca.apoyos.trim() || pca.ajustes.trim() || pca.metas.trim()));
  const showPca = esCam && puedeGestionar;

  const doBaja = async () => {
    if (!basico) return;
    if (bajaMotivo.trim().length < 3) {
      toast.error('Escribe el motivo de la baja (mínimo 3 caracteres).');
      return;
    }
    setBajaBusy(true);
    try {
      await api(`/api/students/${basico.id}/baja`, { method: 'POST', body: { motivo: bajaMotivo.trim() } });
      toast.success('Alumno dado de baja. El historial se conserva y las plantillas faciales fueron eliminadas.');
      setBajaOpen(false);
      navigate('/alumnos');
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setBajaBusy(false);
    }
  };

  const savePca = async () => {
    if (!pca || !basico) return;
    setPcaSaving(true);
    try {
      const saved = await api<Pca>(`/api/students/${basico.id}/pca`, { method: 'PUT', body: pca });
      setPca(saved);
      toast.success('Propuesta Curricular Adaptada guardada.');
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setPcaSaving(false);
    }
  };

  const enrollFace = async (dataUrl: string) => {
    if (!basico) return;
    setFaceBusy(true);
    setFaceMsg(null);
    try {
      const r = await api<{ ok: boolean; mensaje: string; templates: number; calidad: number }>(`/api/students/${basico.id}/face`, {
        method: 'POST',
        body: { imagen_base64: dataUrl },
      });
      setFaceMsg(`${r.mensaje} Plantillas guardadas: ${r.templates}. Calidad de detección: ${(r.calidad * 100).toFixed(0)}%.`);
      toast.success('Plantilla facial inscrita correctamente.');
      await load();
    } catch (e) {
      setFaceMsg((e as Error).message);
      toast.error((e as Error).message);
    } finally {
      setFaceBusy(false);
    }
  };

  const deleteFace = async () => {
    if (!basico) return;
    setFaceBusy(true);
    try {
      await api(`/api/students/${basico.id}/face`, { method: 'DELETE' });
      toast.success('Plantillas faciales eliminadas.');
      setDeleteFaceOpen(false);
      setFaceMsg(null);
      await load();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setFaceBusy(false);
    }
  };

  const downloadBoleta = async () => {
    if (!card) return;
    setBoletaBusy(true);
    try {
      const periodo = currentPeriodo(session!.periods);
      const fn = await apiDownload(
        '/api/reports/boletas',
        { classroom_id: card.classroom.id, periodo, student_ids: [card.student.id], desde: null, hasta: null },
        `boleta_${card.student.apellidos.split(' ')[0].toLowerCase()}.pdf`,
      );
      toast.success(`Boleta generada: ${fn}`);
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setBoletaBusy(false);
    }
  };

  if (loading) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando perfil del alumno…" /></div></div>;
  }
  if (error || !basico) {
    return (
      <div className="page">
        <Link to="/alumnos" className="btn btn-secondary btn-sm mb-2"><ArrowLeft size={15} /> Volver a Alumnos</Link>
        <div className="card"><EmptyState icon={<UserRound size={26} />} title="No se pudo abrir el perfil" text={error ?? 'Alumno no encontrado.'} /></div>
      </div>
    );
  }

  const s = basico;
  const classroom = card?.classroom ?? null;

  return (
    <div className="page">
      <Link to="/alumnos" className="btn btn-ghost btn-sm" style={{ marginBottom: 8, paddingLeft: 4 }}><ArrowLeft size={15} /> Volver a Alumnos</Link>
      <PageHead
        title="Perfil del alumno"
        subtitle="Trayectoria, asistencia, PCA y resguardo biométrico."
        actions={
          puedeGestionar && classroom ? (
            <>
              <button type="button" className="btn btn-secondary" onClick={() => void downloadBoleta()} disabled={boletaBusy}>
                {boletaBusy ? <Spinner size={15} /> : <FileDown size={16} />} Boleta individual
              </button>
              <button type="button" className="btn btn-soft" onClick={() => setEditOpen(true)}><Pencil size={15} /> Editar datos</button>
              {puedeDarBaja && s.activo && (
                <button type="button" className="btn btn-danger" onClick={() => { setBajaMotivo(''); setBajaOpen(true); }}><UserMinus size={15} /> Dar de baja</button>
              )}
            </>
          ) : undefined
        }
      />

      <div className="card card-pad mb-2">
        <div className="detail-hero">
          <Avatar name={s.nombre_completo} size="xl" />
          <div className="who">
            <h1>{s.nombre_completo}</h1>
            <div className="row row-wrap" style={{ marginTop: 6 }}>
              <span className="badge badge-gray">CURP {s.curp ?? 'no registrada'}</span>
              {classroom && <span className="badge badge-green">{classroomDisplayName(classroom, session!.user.id)} · {evalModeLabel(classroom.eval_mode)}</span>}
              <span className={cx('badge', s.activo ? 'badge-green' : 'badge-gray')}>{s.activo ? 'Alumno activo' : 'Baja lógica'}</span>
              {s.fecha_nacimiento && <span className="badge badge-gray">Nacimiento: {fmtDate(s.fecha_nacimiento)}</span>}
            </div>
            <div className="small muted mt-1">
              Tutor: <strong>{s.tutor_nombre || 'No registrado'}</strong>
              {s.tutor_telefono && <> · <Phone size={12} style={{ verticalAlign: -2 }} /> {s.tutor_telefono}</>}
              {s.tutor_email && <> · {s.tutor_email}</>}
            </div>
          </div>
        </div>
      </div>

      {esSecretaria ? (
        <div className="card card-pad">
          <h3 style={{ fontSize: 15.5, marginBottom: 10 }}>Información de inscripción</h3>
          <div className="form-grid">
            <Info label="Grupo actual" value={classroom?.nombre ?? 'Sin grupo activo'} />
            <Info label="Fecha de inscripción" value={fmtDate(s.enrolled_at)} />
            <Info label="Domicilio" value={s.direccion || '—'} />
            <Info label="Consentimiento biométrico" value={s.consentimiento_biometrico ? 'Sí registrado' : 'No registrado'} />
            <Info label="Notas" value={s.notas || '—'} className="span-2" />
          </div>
          <div className="callout callout-info mt-2">
            <ShieldCheck size={18} />
            <span>Como secretaría puedes consultar los datos de inscripción. Las calificaciones, la asistencia detallada y la información biométrica no están disponibles en tu rol.</span>
          </div>
        </div>
      ) : card && metrics ? (
        <>
          <div className="stat-mini-grid mb-2">
            <div className="stat-mini"><span>{metrics.label}</span><b>{metrics.text}</b><div className="tiny muted">{metrics.detail}</div></div>
            <div className="stat-mini"><span>Asistencia</span><b>{card.asistencia.pct !== null ? `${card.asistencia.pct.toFixed(0)}%` : '—'}</b><div className="tiny muted">{card.asistencia.total ? `${card.asistencia.total - card.asistencia.ausentes} de ${card.asistencia.total} días · ${card.asistencia.ausentes} falta(s)` : 'Sin pases de lista'}</div></div>
            <div className="stat-mini"><span>Plantillas faciales</span><b>{s.face_count}</b><div className="tiny muted">{s.consentimiento_biometrico ? (s.face_count ? 'Rostro inscrito con consentimiento' : 'Consentimiento sin rostro inscrito') : 'Sin consentimiento'}</div></div>
            <div className="stat-mini"><span>Evaluaciones capturadas</span><b>{card.periodos.reduce((acc, p) => acc + p.celdas.filter((c) => (card.es_cualitativo ? c.nivel !== null : c.calificacion !== null)).length, 0)}</b><div className="tiny muted">de {card.items.length * 3} celdas en el ciclo</div></div>
          </div>

          <div className="grid grid-2 mb-2" style={{ alignItems: 'start' }}>
            <div className="card chart-card">
              <div className="card-head">
                <div>
                  <div className="card-title">Desempeño por {card.es_cualitativo ? 'campo y taller' : 'campo o disciplina'}</div>
                  <div className="card-sub">{card.es_cualitativo ? 'Porcentaje de logro acumulado en los tres periodos' : 'Promedio acumulado en los tres periodos (escala 5–10 / 6–10)'}</div>
                </div>
              </div>
              {barData.every((b) => !b.tiene) ? (
                <div className="empty-state" style={{ padding: '32px 10px' }}><BookOpenCheck size={26} className="muted" /><p>Aún no hay evaluaciones capturadas para este alumno.</p></div>
              ) : (
                <div style={{ width: '100%', height: Math.max(230, barData.length * 36 + 40) }}>
                  <ResponsiveContainer width="100%" height="100%">
                    <BarChart data={barData} layout="vertical" margin={{ top: 4, right: 24, left: 8, bottom: 0 }}>
                      <CartesianGrid strokeDasharray="3 3" horizontal={false} />
                      <XAxis type="number" domain={[0, card.es_cualitativo ? 100 : 10]} tickFormatter={(v) => (card.es_cualitativo ? `${v}%` : String(v))} />
                      <YAxis type="category" dataKey="name" width={154} tick={{ fontSize: 11 }} />
                      <Tooltip formatter={(value: unknown) => [card.es_cualitativo ? `${value}% de logro` : `${Number(value).toFixed(1)} de promedio`, 'Resultado']} labelFormatter={(_l, payload) => (payload?.[0]?.payload?.full as string) ?? ''} />
                      <Bar dataKey="valor" fill="var(--primary)" radius={[0, 6, 6, 0]} maxBarSize={22} />
                    </BarChart>
                  </ResponsiveContainer>
                </div>
              )}
            </div>

            <div className="card card-pad">
              <div className="card-head">
                <div>
                  <div className="card-title">Trayectoria por periodo</div>
                  <div className="card-sub">Calificaciones o niveles registrados en cada periodo</div>
                </div>
              </div>
              <div className="table-wrap">
                <table className="table compact" style={{ minWidth: 420 }}>
                  <thead>
                    <tr>
                      <th>Rubro</th>
                      {session!.periods.map((p) => <th key={p.numero} className="num">{p.nombre.replace('Periodo', 'P')}</th>)}
                    </tr>
                  </thead>
                  <tbody>
                    {card.items.map((it) => (
                      <tr key={it.id}>
                        <td>
                          <strong style={{ fontWeight: 640 }}>{it.nombre}</strong>
                          <div className="tiny muted">{it.tipo === 'campo' ? 'Campo formativo' : it.tipo === 'taller' ? 'Taller' : campoNombre(it.campo)}{!it.acreditable ? ' · no acreditable' : ''}</div>
                        </td>
                        {[1, 2, 3].map((num) => {
                          const cell = card.periodos.find((p) => p.periodo === num)?.celdas.find((c) => c.item_id === it.id);
                          const val = card.es_cualitativo ? nivelLogroLabel(cell?.nivel) : cell?.calificacion ?? '—';
                          return (
                            <td key={num} className="num">
                              <span className={cx('badge', card.es_cualitativo ? (cell?.nivel === 'requiere_apoyo' ? 'badge-red' : cell?.nivel === 'en_proceso' ? 'badge-amber' : cell?.nivel === 'logrado' ? 'badge-green' : cell?.nivel === 'destacado' ? 'badge-blue' : 'badge-gray') : cell?.calificacion ? (cell.calificacion >= 8 ? 'badge-green' : cell.calificacion >= 6 ? 'badge-amber' : 'badge-red') : 'badge-gray')}>
                                {val}
                              </span>
                            </td>
                          );
                        })}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          </div>

          <div className="grid grid-2 mb-2" style={{ alignItems: 'start' }}>
            <div className="card card-pad">
              <div className="card-head">
                <div>
                  <div className="card-title">Observaciones y sugerencias</div>
                  <div className="card-sub">Notas cualitativas registradas por el personal docente</div>
                </div>
              </div>
              {(() => {
                const items: { key: string; titulo: string; texto: string }[] = [];
                for (const p of card.periodos) {
                  for (const c of p.celdas) {
                    if (!c.observacion.trim()) continue;
                    const it = card.items.find((i) => i.id === c.item_id);
                    items.push({ key: `${p.periodo}-${c.item_id}`, titulo: `${it?.nombre ?? 'Rubro'} · Periodo ${p.periodo}`, texto: c.observacion.trim() });
                  }
                }
                return items.length === 0 ? (
                  <div className="small muted">Sin observaciones registradas. Puedes capturarlas desde Calificaciones → Observaciones.</div>
                ) : (
                  <div className="stack" style={{ gap: 10 }}>
                    {items.map((o) => (
                      <div key={o.key} style={{ borderLeft: '3px solid var(--primary-soft-2)', paddingLeft: 10 }}>
                        <div className="tiny strong" style={{ color: 'var(--muted)' }}>{o.titulo}</div>
                        <div className="small" style={{ marginTop: 2 }}>{o.texto}</div>
                      </div>
                    ))}
                  </div>
                );
              })()}
            </div>

            <div className="stack">
              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title"><UserRound size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Datos de contacto y notas</div>
                  </div>
                  {puedeGestionar && <button type="button" className="card-link" onClick={() => setEditOpen(true)}><Pencil size={13} /> Editar</button>}
                </div>
                <div className="form-grid">
                  <Info label="Tutor" value={s.tutor_nombre || '—'} />
                  <Info label="Teléfono" value={s.tutor_telefono || '—'} />
                  <Info label="Correo" value={s.tutor_email || '—'} className="span-2" />
                  <Info label="Domicilio" value={s.direccion || '—'} className="span-2" />
                  <Info label={esCam ? 'Condición / barreras' : 'Notas de salud o apoyo'} value={s.discapacidad || '—'} className="span-2" />
                  <Info label="Notas generales" value={s.notas || '—'} className="span-2" />
                </div>
              </div>

              {hasPcaContent && !esCam && (
                <div className="card card-pad">
                  <div className="card-title mb-2">Propuesta Curricular Adaptada</div>
                  <PcaReadOnly pca={pca!} />
                </div>
              )}
            </div>
          </div>

          {showPca && pca && (
            <div className="card card-pad mb-2">
              <div className="card-head">
                <div>
                  <div className="card-title">Propuesta Curricular Adaptada (PCA)</div>
                  <div className="card-sub">Ajustes razonables y apoyos individuales para el alumno · Ciclo {pca.ciclo_escolar}. Se incluyen en su informe de evaluación CAM.</div>
                </div>
                <button type="button" className="btn btn-primary" onClick={() => void savePca()} disabled={pcaSaving || !s.activo}>
                  {pcaSaving ? <Spinner size={15} /> : <Save size={16} />} Guardar PCA
                </button>
              </div>
              <div className="form-grid">
                <Field label="Diagnóstico, condición o barreras para el aprendizaje y la participación">
                  <textarea className="textarea" rows={3} value={pca.diagnostico} onChange={(e) => setPca({ ...pca, diagnostico: e.target.value })} maxLength={4000} />
                </Field>
                <Field label="Apoyos y recursos que requiere">
                  <textarea className="textarea" rows={3} value={pca.apoyos} onChange={(e) => setPca({ ...pca, apoyos: e.target.value })} maxLength={4000} />
                </Field>
                <Field label="Ajustes razonables en metodología, evaluación, materiales o accesibilidad">
                  <textarea className="textarea" rows={3} value={pca.ajustes} onChange={(e) => setPca({ ...pca, ajustes: e.target.value })} maxLength={4000} />
                </Field>
                <Field label="Metas y aprendizajes esperados para el ciclo">
                  <textarea className="textarea" rows={3} value={pca.metas} onChange={(e) => setPca({ ...pca, metas: e.target.value })} maxLength={4000} />
                </Field>
              </div>
            </div>
          )}

          {puedeGestionar && session!.school.face_enabled && (
            <div className="card card-pad mb-2">
              <div className="card-head">
                <div>
                  <div className="card-title"><Camera size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Reconocimiento facial</div>
                  <div className="card-sub">Inscribe hasta 3 plantillas del rostro para el pase de lista. Solo se guardan vectores matemáticos cifrados, nunca la fotografía.</div>
                </div>
                <span className="badge badge-teal">{s.face_count} plantilla(s)</span>
              </div>
              {!s.consentimiento_biometrico ? (
                <div className="callout callout-warn">
                  <CameraOff size={18} />
                  <div>
                    <strong>No hay consentimiento biométrico registrado.</strong> Para inscribir el rostro, primero edita los datos del alumno y
                    registra la autorización de la madre, padre o persona tutora. La asistencia manual sigue disponible.
                  </div>
                </div>
              ) : !s.activo ? (
                <div className="callout callout-info"><CameraOff size={18} /><span>El alumno está dado de baja; no se pueden inscribir ni conservar plantillas faciales.</span></div>
              ) : (
                <>
                  {faceMsg && (
                    <div className={cx('callout mb-2', /correctamente|Plantillas guardadas/.test(faceMsg) && !/no se|No se|inválid|Error/.test(faceMsg) ? 'callout-success' : 'callout-warn')}>
                      <ShieldCheck size={18} /><span>{faceMsg}</span>
                    </div>
                  )}
                  <div className="face-panel">
                    <CameraCapture onCapture={(dataUrl) => enrollFace(dataUrl)} busy={faceBusy} captureLabel="Inscribir rostro" />
                    <div className="stack" style={{ gap: 10 }}>
                      <div className="callout callout-info">
                        <ShieldCheck size={18} />
                        <div>
                          <strong>Buenas prácticas:</strong> rostro de frente, sin gorra ni cubrebocas, con luz uniforme y sin contraluz. Para
                          alumnos pequeños o de CAM, explica el proceso y detente si muestra incomodidad.
                        </div>
                      </div>
                      <div className="small muted">
                        Umbral actual del plantel: <strong>{session!.school.face_threshold.toFixed(2)}</strong>. Cada inscripción conserva como
                        máximo las tres plantillas más recientes. La coincidencia siempre se revisa antes de guardar la asistencia.
                      </div>
                      {s.face_count > 0 && (
                        <button type="button" className="btn btn-danger" style={{ alignSelf: 'flex-start' }} onClick={() => setDeleteFaceOpen(true)} disabled={faceBusy}>
                          <Trash2 size={15} /> Eliminar plantillas faciales
                        </button>
                      )}
                    </div>
                  </div>
                </>
              )}
            </div>
          )}
        </>
      ) : null}

      {classroom && (
        <StudentFormModal
          open={editOpen}
          initial={s}
          classroomId={classroom.id}
          classroomName={classroom.nombre}
          esCam={esCam}
          esSecretaria={esSecretaria}
          onClose={() => setEditOpen(false)}
          onSaved={() => { setEditOpen(false); void load(); }}
        />
      )}

      <ConfirmModal
        open={bajaOpen}
        title="Dar de baja al alumno"
        confirmLabel="Confirmar baja"
        danger
        busy={bajaBusy}
        onClose={() => { if (!bajaBusy) setBajaOpen(false); }}
        onConfirm={() => void doBaja()}
      >
        <p>La baja de <strong>{s.nombre_completo}</strong> es lógica: se conserva su historial y se eliminan sus plantillas faciales. Dejará de aparecer en pases de lista y evaluaciones activas.</p>
        <Field label="Motivo de la baja *">
          <textarea className="textarea" rows={3} maxLength={300} value={bajaMotivo} onChange={(e) => setBajaMotivo(e.target.value)} placeholder="Ej. Cambio de escuela…" />
        </Field>
      </ConfirmModal>

      <ConfirmModal
        open={deleteFaceOpen}
        title="Eliminar plantillas faciales"
        confirmLabel="Eliminar plantillas"
        danger
        busy={faceBusy}
        onClose={() => { if (!faceBusy) setDeleteFaceOpen(false); }}
        onConfirm={() => void deleteFace()}
      >
        <p>Se eliminarán todas las plantillas faciales de <strong>{s.nombre_completo}</strong>. El consentimiento registrado se conserva; el alumno podrá seguir usando la asistencia manual.</p>
      </ConfirmModal>
    </div>
  );
}

function Info({ label, value, className }: { label: string; value: string; className?: string }) {
  return (
    <div className={className}>
      <div className="tiny muted">{label}</div>
      <div style={{ fontSize: 13.4, fontWeight: 560, whiteSpace: 'pre-wrap' }}>{value}</div>
    </div>
  );
}

function PcaReadOnly({ pca }: { pca: Pca }) {
  return (
    <div className="stack" style={{ gap: 8 }}>
      {[
        ['Diagnóstico / barreras', pca.diagnostico],
        ['Apoyos', pca.apoyos],
        ['Ajustes razonables', pca.ajustes],
        ['Metas y aprendizajes esperados', pca.metas],
      ]
        .filter(([, v]) => v.trim())
        .map(([k, v]) => (
          <div key={k}>
            <div className="tiny muted strong">{k}</div>
            <div className="small" style={{ whiteSpace: 'pre-wrap' }}>{v}</div>
          </div>
        ))}
    </div>
  );
}

export function FacePill({ student }: { student: Student }) {
  return <span className="badge badge-gray">{student.face_count}</span>;
}

export function _unusedNiveles() {
  return NIVELES;
}
