// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import {
  AlertTriangle,
  Camera,
  CameraOff,
  Check,
  CheckCheck,
  CheckCircle2,
  Clock3,
  ClipboardList,
  Eraser,
  FileCheck2,
  History,
  Save,
  ShieldCheck,
  UserX,
  Video,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type {
  AttendanceHistoryRow,
  AttendanceRecord,
  AttendanceSession,
  Classroom,
  EstadoAsistencia,
  FaceMatch,
  FaceRecognizeResponse,
} from '../types';
import { Avatar, EmptyState, Field, LoadingBlock, Msg, PageHead, Spinner, cx, useCamera } from '../components/ui';
import { classroomDisplayName, fmtDate, todayISO, addDaysISO } from '../utils';

const ESTADOS: { id: EstadoAsistencia; label: string; icon: React.ReactNode }[] = [
  { id: 'presente', label: 'Presente', icon: <Check size={15} /> },
  { id: 'ausente', label: 'Ausente', icon: <UserX size={15} /> },
  { id: 'retardo', label: 'Retardo', icon: <Clock3 size={15} /> },
  { id: 'justificado', label: 'Justificado', icon: <FileCheck2 size={15} /> },
];

function summaryOf(records: AttendanceRecord[]) {
  const s = { presentes: 0, ausentes: 0, retardos: 0, justificados: 0, pendientes: 0, total: records.length };
  for (const r of records) {
    if (r.estado === 'presente') s.presentes++;
    else if (r.estado === 'ausente') s.ausentes++;
    else if (r.estado === 'retardo') s.retardos++;
    else if (r.estado === 'justificado') s.justificados++;
    else s.pendientes++;
  }
  return s;
}

export function AttendancePage() {
  const { session } = useAuth();
  const toast = useToast();
  const canEdit = session!.user.rol === 'director' || session!.user.rol === 'subdirector' || session!.user.rol === 'docente';
  const [classrooms, setClassrooms] = useState<Classroom[]>([]);
  const [classroomId, setClassroomId] = useState<number | null>(null);
  const [fecha, setFecha] = useState(todayISO());
  const [mode, setMode] = useState<'manual' | 'camara'>('manual');
  const [data, setData] = useState<AttendanceSession | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadingList, setLoadingList] = useState(true);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [history, setHistory] = useState<AttendanceHistoryRow[]>([]);

  useEffect(() => {
    (async () => {
      try {
        const cs = await api<Classroom[]>('/api/classrooms');
        setClassrooms(cs);
        const active = cs.find((c) => c.activo);
        if (active) setClassroomId(active.id);
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setLoadingList(false);
      }
    })();
  }, []);

  const loadHistory = useCallback(async (cid: number) => {
    try {
      const desde = addDaysISO(todayISO(), -29);
      setHistory(await api<AttendanceHistoryRow[]>(`/api/classrooms/${cid}/attendance/history?desde=${desde}&hasta=${todayISO()}`));
    } catch {
      setHistory([]);
    }
  }, []);

  const loadAttendance = useCallback(
    async (cid: number, f: string) => {
      setLoading(true);
      setError(null);
      try {
        const d = await api<AttendanceSession>(`/api/classrooms/${cid}/attendance?fecha=${f}`);
        setData(d);
        setDirty(false);
      } catch (e) {
        setError((e as Error).message);
        setData(null);
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  useEffect(() => {
    if (classroomId !== null) {
      void loadAttendance(classroomId, fecha);
      void loadHistory(classroomId);
    }
  }, [classroomId, fecha, loadAttendance, loadHistory]);

  const activeClassrooms = useMemo(() => classrooms.filter((c) => c.activo), [classrooms]);
  const selectedClassroom = classrooms.find((c) => c.id === classroomId) ?? null;
  const stats = data ? summaryOf(data.registros) : null;

  const updateRecord = (studentId: number, patch: Partial<AttendanceRecord>, manual = true) => {
    setData((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        registros: prev.registros.map((r) =>
          r.student_id === studentId ? { ...r, ...patch, metodo: patch.metodo ?? (manual ? 'manual' : r.metodo) } : r,
        ),
      };
    });
    setDirty(true);
  };

  const markAll = (estado: EstadoAsistencia) => {
    setData((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        registros: prev.registros.map((r) => ({
          ...r,
          estado,
          metodo: 'manual',
          observacion: estado === 'pendiente' ? '' : r.observacion,
        })),
      };
    });
    setDirty(true);
  };

  const save = async (cerrar: boolean) => {
    if (!data || !classroomId) return;
    if (cerrar && data.registros.some((r) => r.estado === 'pendiente')) {
      toast.error('Aún hay alumnos pendientes. Marca a todos antes de cerrar el pase de lista.');
      return;
    }
    setSaving(true);
    try {
      const res = await api<AttendanceSession>(`/api/classrooms/${classroomId}/attendance`, {
        method: 'POST',
        body: {
          fecha,
          registros: data.registros.map((r) => ({
            student_id: r.student_id,
            estado: r.estado,
            observacion: r.observacion,
            metodo: r.metodo,
          })),
          cerrar,
        },
      });
      setData(res);
      setDirty(false);
      toast.success(cerrar ? 'Pase de lista guardado y cerrado.' : 'Asistencia guardada.');
      void loadHistory(classroomId);
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setSaving(false);
    }
  };

  const handleMatches = useCallback((matches: FaceMatch[], autoMark: boolean) => {
    if (!autoMark || matches.length === 0) return;
    const byId = new Map(matches.map((m) => [m.student_id, m]));
    setData((prev) => {
      if (!prev) return prev;
      let changed = false;
      const registros = prev.registros.map((r) => {
        const hit = byId.get(r.student_id);
        if (hit && r.estado !== 'presente') {
          changed = true;
          return { ...r, estado: 'presente' as EstadoAsistencia, metodo: 'facial' as const };
        }
        return r;
      });
      if (!changed) return prev;
      return { ...prev, registros };
    });
    setDirty(true);
  }, []);

  if (loadingList) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando grupos…" /></div></div>;
  }

  return (
    <div className="page">
      <PageHead
        title="Asistencia"
        subtitle="Pase de lista diario por grupo. Puedes tomarlo manualmente o apoyarte con la cámara; siempre queda bajo tu revisión antes de guardar."
      />

      {activeClassrooms.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<ClipboardList size={27} />}
            title="No hay grupos activos"
            text={['director', 'subdirector'].includes(session!.user.rol) ? 'Crea un grupo y asígnale docente para comenzar a tomar asistencia.' : 'El director aún no te ha asignado un grupo activo.'}
            action={['director', 'subdirector'].includes(session!.user.rol) ? <Link className="btn btn-primary" to="/grupos">Ir a Grupos</Link> : undefined}
          />
        </div>
      ) : (
        <>
          <div className="att-toolbar">
            <div className="toolbar">
              <Field label="Grupo">
                <select
                  className="select"
                  value={classroomId ?? ''}
                  onChange={(e) => {
                    setClassroomId(Number(e.target.value));
                    setMode('manual');
                  }}
                >
                  {activeClassrooms.map((c) => (
                    <option key={c.id} value={c.id}>{classroomDisplayName(c, session!.user.id)} · {c.students_count} alumno{c.students_count === 1 ? '' : 's'}</option>
                  ))}
                </select>
              </Field>
              <Field label="Fecha">
                <input className="input" type="date" value={fecha} max={todayISO()} onChange={(e) => setFecha(e.target.value || todayISO())} />
              </Field>
              {canEdit && (
                <Field label="Modo de captura">
                  <div className="segmented soft">
                    <button type="button" className={cx('seg-btn', mode === 'manual' && 'active')} onClick={() => setMode('manual')}><ClipboardList size={14} style={{ verticalAlign: -2, marginRight: 4 }} />Manual</button>
                    <button type="button" className={cx('seg-btn', mode === 'camara' && 'active')} onClick={() => setMode('camara')}><Camera size={14} style={{ verticalAlign: -2, marginRight: 4 }} />Cámara</button>
                  </div>
                </Field>
              )}
            </div>
            {data && (
              <div className="row row-wrap">
                <span className={cx('badge', data.estado === 'cerrada' ? 'badge-green' : 'badge-amber')}>
                  {data.estado === 'cerrada' ? <CheckCircle2 size={12} /> : <Clock3 size={12} />}
                  {data.estado === 'cerrada' ? 'Pase cerrado' : 'Pase abierto'}
                </span>
                {data.existe && <span className="badge badge-gray">Método: {data.metodo}</span>}
                {dirty && <span className="badge badge-amber">Cambios sin guardar</span>}
              </div>
            )}
          </div>

          {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

          {loading && !data && <div className="card"><LoadingBlock label="Cargando pase de lista…" /></div>}

          {data && stats && (
            <>
              <div className="status-tabs">
                <span className="stat-chip green"><CheckCircle2 size={15} /> Presentes <b>{stats.presentes}</b></span>
                <span className="stat-chip red"><UserX size={15} /> Ausentes <b>{stats.ausentes}</b></span>
                <span className="stat-chip amber"><Clock3 size={15} /> Retardos <b>{stats.retardos}</b></span>
                <span className="stat-chip blue"><FileCheck2 size={15} /> Justificados <b>{stats.justificados}</b></span>
                <span className="stat-chip gray"><Clock3 size={15} /> Pendientes <b>{stats.pendientes}</b></span>
                {canEdit && (
                  <div className="row" style={{ marginLeft: 'auto', gap: 7 }}>
                    <button type="button" className="btn btn-soft btn-sm" onClick={() => markAll('presente')} disabled={saving}>
                      <CheckCheck size={15} /> Todos presentes
                    </button>
                    <button type="button" className="btn btn-secondary btn-sm" onClick={() => markAll('pendiente')} disabled={saving}>
                      <Eraser size={14} /> Limpiar
                    </button>
                  </div>
                )}
              </div>

              {data.registros.length === 0 ? (
                <div className="card">
                  <EmptyState
                    icon={<ClipboardList size={27} />}
                    title="Este grupo aún no tiene alumnos activos"
                    text="Da de alta a los alumnos para poder registrar su asistencia."
                    action={canEdit ? <Link to="/alumnos" className="btn btn-primary">Ir a Alumnos</Link> : undefined}
                  />
                </div>
              ) : mode === 'camara' && canEdit ? (
                <FaceScanner
                  classroomId={data.classroom_id}
                  records={data.registros}
                  onMatches={handleMatches}
                  onMarkPresent={(id) => updateRecord(id, { estado: 'presente', metodo: 'facial' }, false)}
                />
              ) : null}

              <div className={cx('att-list', mode === 'camara' && canEdit && 'mt-2')}>
                {data.registros.map((r) => (
                  <div key={r.student_id} className={cx('att-row', `is-${r.estado}`)}>
                    <div className="who">
                      <Avatar name={r.nombre} size="sm" />
                      <div style={{ minWidth: 0 }}>
                        <strong>{r.nombre}</strong>
                        <span>{r.metodo === 'facial' && r.estado !== 'pendiente' ? 'Reconocimiento facial confirmado' : r.estado === 'pendiente' ? 'Sin registrar' : 'Registro manual'}</span>
                      </div>
                    </div>
                    {canEdit ? (
                      <div className="att-actions" role="group" aria-label={`Asistencia de ${r.nombre}`}>
                        {ESTADOS.map((e) => (
                          <button
                            key={e.id}
                            type="button"
                            className={cx('status-btn', r.estado === e.id && `on-${e.id}`)}
                            onClick={() => updateRecord(r.student_id, { estado: r.estado === e.id ? 'pendiente' : e.id }, true)}
                            disabled={saving}
                            aria-pressed={r.estado === e.id}
                          >
                            {e.icon} {e.label}
                          </button>
                        ))}
                      </div>
                    ) : (
                      <span className={cx('badge', r.estado === 'presente' ? 'badge-green' : r.estado === 'ausente' ? 'badge-red' : r.estado === 'retardo' ? 'badge-amber' : r.estado === 'justificado' ? 'badge-blue' : 'badge-gray')}>
                        {ESTADOS.find((e) => e.id === r.estado)?.label ?? 'Pendiente'}
                      </span>
                    )}
                    {canEdit && (
                      <div className="att-obs">
                        <label htmlFor={`obs-${r.student_id}`}>Observación</label>
                        <input
                          id={`obs-${r.student_id}`}
                          className="input"
                          value={r.observacion}
                          maxLength={300}
                          placeholder="Opcional: motivo, justificación, incidencia…"
                          onChange={(e) => updateRecord(r.student_id, { observacion: e.target.value }, false)}
                          disabled={saving}
                        />
                      </div>
                    )}
                    {!canEdit && r.observacion && <div className="att-obs"><span className="small muted">{r.observacion}</span></div>}
                  </div>
                ))}
              </div>

              {canEdit && (
                <div className="card card-pad mt-2" style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
                  <div className="small muted">
                    {dirty ? 'Hay cambios sin guardar en el pase de lista.' : data.existe ? `Última captura: ${data.cerrada_en ? fmtDate(data.cerrada_en, { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' }) : 'guardada'}.` : 'Aún no se ha guardado este pase de lista.'}
                    {stats.pendientes > 0 && ' Puedes guardar avances y cerrar cuando todos estén marcados.'}
                  </div>
                  <div className="row row-wrap">
                    <button type="button" className="btn btn-secondary" onClick={() => void save(false)} disabled={saving || !dirty}>
                      {saving ? <Spinner size={15} /> : <Save size={16} />} Guardar avance
                    </button>
                    <button type="button" className="btn btn-primary" onClick={() => void save(true)} disabled={saving || stats.pendientes > 0}>
                      {saving ? <Spinner size={15} /> : <CheckCircle2 size={16} />} Guardar y cerrar
                    </button>
                  </div>
                </div>
              )}
            </>
          )}

          <div className="card card-pad mt-3">
            <div className="card-head">
              <div>
                <div className="card-title"><History size={16} style={{ verticalAlign: -3, marginRight: 6 }} />Historial reciente</div>
                <div className="card-sub">Últimos 30 días · {selectedClassroom?.nombre ?? ''}</div>
              </div>
            </div>
            {history.length === 0 ? (
              <div className="small muted">Todavía no hay pases de lista guardados en los últimos 30 días.</div>
            ) : (
              <div className="table-wrap">
                <table className="table compact" style={{ minWidth: 560 }}>
                  <thead>
                    <tr><th>Fecha</th><th>Estado</th><th className="num">Presentes</th><th className="num">Ausentes</th><th className="num">Retardos</th><th className="num">Justif.</th><th>Método</th></tr>
                  </thead>
                  <tbody>
                    {history.slice(0, 10).map((h) => (
                      <tr key={h.fecha} style={{ cursor: 'pointer' }} onClick={() => setFecha(h.fecha)} title="Ver este día">
                        <td><strong>{fmtDate(h.fecha, { weekday: 'short', day: '2-digit', month: 'short' })}</strong></td>
                        <td><span className={cx('badge', h.estado === 'cerrada' ? 'badge-green' : 'badge-amber')}>{h.estado}</span></td>
                        <td className="num">{h.resumen.presentes}</td>
                        <td className="num">{h.resumen.ausentes}</td>
                        <td className="num">{h.resumen.retardos}</td>
                        <td className="num">{h.resumen.justificados}</td>
                        <td>{h.metodo}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function FaceScanner({
  classroomId,
  records,
  onMatches,
  onMarkPresent,
}: {
  classroomId: number;
  records: AttendanceRecord[];
  onMatches: (matches: FaceMatch[], autoMark: boolean) => void;
  onMarkPresent: (studentId: number) => void;
}) {
  const cam = useCamera();
  const [autoMark, setAutoMark] = useState(true);
  const [result, setResult] = useState<FaceRecognizeResponse | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  const autoMarkRef = useRef(autoMark);
  autoMarkRef.current = autoMark;
  const busyRef = useRef(false);
  const pausedRef = useRef(false);
  const hitsRef = useRef<Map<number, number>>(new Map());
  const onMatchesRef = useRef(onMatches);
  onMatchesRef.current = onMatches;

  useEffect(() => {
    if (!cam.active) return;
    pausedRef.current = false;
    hitsRef.current = new Map();
    setScanError(null);
    const run = async () => {
      if (busyRef.current || pausedRef.current) return;
      const frame = cam.grabFrame(760, 0.8);
      if (!frame) return;
      busyRef.current = true;
      try {
        const r = await api<FaceRecognizeResponse>(`/api/classrooms/${classroomId}/reconocer`, {
          method: 'POST',
          body: { imagen_base64: frame },
        });
        // Cuenta lecturas consecutivas por alumno: con marcado automático se
        // requieren 2 fotogramas seguidos para reducir falsos positivos.
        const counts = new Map<number, number>();
        for (const m of r.coincidencias) {
          counts.set(m.student_id, (hitsRef.current.get(m.student_id) ?? 0) + 1);
        }
        hitsRef.current = counts;
        const filtered = autoMarkRef.current
          ? r.coincidencias.filter((m) => (counts.get(m.student_id) ?? 0) >= 2)
          : r.coincidencias;
        const shown: FaceRecognizeResponse = { ...r, coincidencias: filtered };
        setResult(shown);
        setScanError(null);
        onMatchesRef.current(shown.coincidencias, autoMarkRef.current);
      } catch (e) {
        pausedRef.current = true;
        setScanError((e as Error).message);
      } finally {
        busyRef.current = false;
        setTick((t) => t + 1);
      }
    };
    const first = window.setTimeout(() => void run(), 500);
    const iv = window.setInterval(() => void run(), 1800);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(iv);
    };
  }, [cam.active, cam.grabFrame, classroomId]);

  const retry = () => {
    setScanError(null);
    pausedRef.current = false;
    setTick((t) => t + 1);
  };

  const presentIds = new Set(records.filter((r) => r.estado === 'presente').map((r) => r.student_id));
  return (
    <div className="card card-pad">
      <div className="card-head">
        <div>
          <div className="card-title">Reconocimiento facial en el aula</div>
          <div className="card-sub">La cámara detecta rostros y los compara solo con alumnos de este grupo que tengan consentimiento y plantilla inscrita. Los fotogramas se procesan en el servidor local y no se guardan.</div>
        </div>
        <span className="badge badge-green"><ShieldCheck size={12} /> Inferencia local</span>
      </div>
      <div className="face-panel">
        <div className="stack" style={{ gap: 10 }}>
          <div className="video-wrap">
            <video ref={cam.videoRef} autoPlay playsInline muted />
            {!cam.active && (
              <div className="video-placeholder">
                <CameraOff size={36} />
                <span>Enciende la cámara para reconocer a los alumnos. Si la luz es baja o hay contraluz, usa el pase de lista manual.</span>
              </div>
            )}
            {cam.active && (
              <div className="video-meta"><span className="rec-dot" /> Analizando… {result ? `(${result.ms} ms)` : ''}</div>
            )}
          </div>
          {cam.error && <div className="callout callout-warn"><AlertTriangle size={17} /><span>{cam.error}</span></div>}
          <div className="row row-wrap">
            {!cam.active ? (
              <button type="button" className="btn btn-primary" onClick={() => void cam.start()}>
                <Video size={16} /> Encender cámara
              </button>
            ) : (
              <button type="button" className="btn btn-secondary" onClick={cam.stop}>
                <CameraOff size={16} /> Apagar cámara
              </button>
            )}
            <label className="checkbox-row" style={{ marginLeft: 'auto', alignItems: 'center' }}>
              <input type="checkbox" checked={autoMark} onChange={(e) => setAutoMark(e.target.checked)} />
              <span className="small">Marcar presentes automáticamente</span>
            </label>
          </div>
        </div>
        <div className="stack" style={{ gap: 10 }}>
          {scanError && (
            <div className="callout callout-warn">
              <AlertTriangle size={18} />
              <div style={{ flex: 1 }}>
                <strong>No se pudo reconocer.</strong> {scanError}
                <div className="mt-1"><button type="button" className="btn btn-secondary btn-sm" onClick={retry}>Reintentar</button></div>
              </div>
            </div>
          )}
          {!scanError && !cam.active && (
            <div className="callout callout-info">
              <Camera size={18} />
              <span>Al encender la cámara, sostén el dispositivo frente al grupo o pide a cada alumno acercarse. Solo se marcan coincidencias que superen el umbral configurado; revisa la lista antes de guardar.</span>
            </div>
          )}
          {cam.active && !result && !scanError && <div className="small muted row"><Spinner size={15} /> Primer análisis en curso…</div>}
          {result && (
            <>
              <div className="row row-wrap">
                <span className="badge badge-gray">{result.caras_detectadas} rostro(s) detectado(s)</span>
                <span className="badge badge-green">{result.coincidencias.length} coincidencia(s)</span>
                {result.coincidencias_ambiguas > 0 && (
                  <span className="badge badge-amber">{result.coincidencias_ambiguas} lectura(s) ambigua(s) descartada(s)</span>
                )}
                <span className="badge badge-gray">Umbral {result.umbral.toFixed(2)}</span>
              </div>
              {result.coincidencias.length === 0 ? (
                <div className="small muted">
                  {result.caras_detectadas === 0
                    ? 'No se detecta un rostro completo. Mejora la iluminación, evita tapabocas o gorras y mira de frente a la cámara.'
                    : result.coincidencias_ambiguas > 0
                      ? 'Dos alumnos tienen coincidencias demasiado parecidas; por seguridad no se propone ninguno. Usa el pase de lista manual.'
                      : autoMark
                        ? 'Se requiere que la misma coincidencia aparezca en dos lecturas consecutivas antes de proponerla. Mantén el rostro frente a la cámara o usa el registro manual.'
                        : 'Hay rostros frente a la cámara, pero ninguno supera el umbral de coincidencia. Puedes seguir con el registro manual.'}
                </div>
              ) : (
                <div className="match-list">
                  {result.coincidencias.map((m) => {
                    const rec = records.find((r) => r.student_id === m.student_id);
                    const ya = presentIds.has(m.student_id);
                    return (
                      <div key={m.student_id} className={cx('match-row', ya && 'good')}>
                        <Avatar name={m.nombre} size="sm" />
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <strong>{m.nombre}</strong>
                          <span>Similitud {(m.similitud * 100).toFixed(0)}% · {rec?.estado === 'presente' ? 'Ya marcado presente' : autoMark ? 'Se marcará presente al guardar' : 'Coincidencia sugerida'}</span>
                        </div>
                        {!ya && (
                          <button type="button" className="btn btn-soft btn-sm" onClick={() => onMarkPresent(m.student_id)}>
                            <Check size={14} /> Marcar presente
                          </button>
                        )}
                        {ya && <span className="badge badge-green"><CheckCircle2 size={12} /> Presente</span>}
                      </div>
                    );
                  })}
                </div>
              )}
            </>
          )}
          <div className="hint">
            <strong>Nota:</strong> cada fotograma se analiza localmente y se descarta. No se guardan fotografías del alumnado; solo se inscriben plantillas matemáticas cifradas con el consentimiento de la madre, padre o tutor. Con el marcado automático se exigen dos lecturas consecutivas y un margen entre el mejor y el segundo alumno; si hay duda, usa el pase de lista manual.
          </div>
        </div>
      </div>
    </div>
  );
}
