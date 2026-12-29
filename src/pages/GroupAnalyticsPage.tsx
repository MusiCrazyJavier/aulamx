// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import {
  AlertTriangle,
  ArrowLeft,
  BarChart3,
  BookOpenCheck,
  CheckCircle2,
  FileDown,
  UsersRound,
} from 'lucide-react';
import { Bar, BarChart, CartesianGrid, ResponsiveContainer, Tooltip, XAxis, YAxis } from 'recharts';
import { api, apiDownload } from '../api';
import { useAuth, useToast } from '../context';
import type { ClassroomAnalytics } from '../types';
import { Avatar, EmptyState, LoadingBlock, Msg, PeriodTabs, Spinner, cx } from '../components/ui';
import { campoNombre, currentPeriodo, evalModeLabel, nivelNombre } from '../utils';

export function GroupAnalyticsPage() {
  const { id } = useParams();
  const cid = Number(id);
  const [search] = useSearchParams();
  const { session } = useAuth();
  const toast = useToast();
  const navigate = useNavigate();
  const periods = session!.periods;
  const initial = Number(search.get('periodo')) || currentPeriodo(periods);
  const [periodo, setPeriodo] = useState([1, 2, 3].includes(initial) ? initial : currentPeriodo(periods));
  const [data, setData] = useState<ClassroomAnalytics | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [pdfBusy, setPdfBusy] = useState(false);

  const load = useCallback(async (p: number) => {
    setLoading(true);
    setError(null);
    try {
      setData(await api<ClassroomAnalytics>(`/api/classrooms/${cid}/analytics?periodo=${p}`));
    } catch (e) {
      setError((e as Error).message);
      setData(null);
    } finally {
      setLoading(false);
    }
  }, [cid]);

  useEffect(() => {
    if (Number.isFinite(cid)) void load(periodo);
  }, [cid, periodo, load]);

  const esCual = data?.classroom.eval_mode === 'cualitativa';
  const chartData = useMemo(() => {
    if (!data) return [];
    return data.items.map((it) => ({
      name: it.nombre.length > 32 ? it.nombre.slice(0, 31) + '…' : it.nombre,
      full: it.nombre,
      valor: (esCual ? it.pct_logro : it.promedio) ?? 0,
      tiene: esCual ? it.pct_logro !== null : it.promedio !== null,
      acreditable: it.acreditable,
    }));
  }, [data, esCual]);
  const itemsConDatos = data ? data.items.filter((i) => (esCual ? i.pct_logro !== null : i.promedio !== null)).length : 0;
  const enRiesgo = data ? data.estudiantes.filter((e) => e.en_riesgo).length : 0;

  const downloadPdf = async () => {
    if (!data) return;
    setPdfBusy(true);
    try {
      const fn = await apiDownload(
        '/api/reports/resumen.pdf',
        { classroom_id: cid, periodo, student_ids: null, desde: null, hasta: null },
        `resumen_${data.classroom.nombre}.pdf`,
      );
      toast.success(`Resumen generado: ${fn}`);
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setPdfBusy(false);
    }
  };

  if (loading && !data) {
    return <div className="page"><div className="card"><LoadingBlock label="Analizando el grupo…" /></div></div>;
  }
  if (error || !data) {
    return (
      <div className="page">
        <Link to="/grupos" className="btn btn-secondary btn-sm mb-2"><ArrowLeft size={15} /> Volver a Grupos</Link>
        <div className="card"><EmptyState icon={<BarChart3 size={26} />} title="No se pudo cargar el análisis" text={error ?? 'Grupo no encontrado.'} /></div>
      </div>
    );
  }

  return (
    <div className="page">
      <div className="breadcrumb"><button type="button" onClick={() => navigate('/grupos')}>Grupos</button> / <span>Analítica</span></div>
      <div className="page-head">
        <div>
          <h1>{data.classroom.nombre} <span className="badge badge-green" style={{ verticalAlign: 'middle', marginLeft: 6 }}>{data.periodo_nombre}</span></h1>
          <div className="page-sub">
            {nivelNombre(data.classroom.nivel)} · {evalModeLabel(data.classroom.eval_mode)}{data.classroom.teacher_name ? ` · Docente: ${data.classroom.teacher_name}` : ' · Sin docente asignado'}
          </div>
        </div>
        <div className="page-actions">
          <PeriodTabs periods={periods} value={periodo} onChange={setPeriodo} />
          <Link className="btn btn-secondary" to={`/calificaciones`}><BookOpenCheck size={15} /> Calificaciones</Link>
          <button type="button" className="btn btn-primary" onClick={() => void downloadPdf()} disabled={pdfBusy}>
            {pdfBusy ? <Spinner size={15} /> : <FileDown size={16} />} Resumen PDF
          </button>
        </div>
      </div>

      <div className="stat-mini-grid mb-2">
        <div className="stat-mini"><span>Alumnos activos</span><b>{data.students_count}</b><div className="tiny muted">Grupo {data.classroom.nombre}</div></div>
        <div className="stat-mini"><span>Asistencia media</span><b>{data.asistencia_pct !== null ? `${data.asistencia_pct.toFixed(0)}%` : '—'}</b><div className="tiny muted">Meta del plantel: {session!.school.alerta_asistencia}%</div></div>
        <div className="stat-mini"><span>Rubros con datos</span><b>{itemsConDatos}/{data.items.length}</b><div className="tiny muted">{esCual ? '% de logro por rubro' : 'Promedio por rubro'}</div></div>
        <div className="stat-mini"><span>Alumnos en riesgo</span><b style={{ color: enRiesgo ? 'var(--red-fg)' : 'var(--mint-fg)' }}>{enRiesgo}</b><div className="tiny muted">Por desempeño o asistencia</div></div>
      </div>

      <div className="grid grid-2 mb-2" style={{ alignItems: 'start' }}>
        <div className="card chart-card">
          <div className="card-head">
            <div>
              <div className="card-title">Resultados por rubro</div>
              <div className="card-sub">{esCual ? 'Porcentaje de alumnos en Logrado o Destacado' : 'Promedio del grupo en el periodo'} · {data.periodo_nombre}</div>
            </div>
          </div>
          {itemsConDatos === 0 ? (
            <div className="empty-state" style={{ padding: '34px 10px' }}>
              <BarChart3 size={27} className="muted" />
              <h3>Sin evaluaciones capturadas</h3>
              <p>Captura calificaciones o niveles de este periodo para ver la analítica del grupo.</p>
              <Link className="btn btn-primary" to="/calificaciones">Ir a Calificaciones</Link>
            </div>
          ) : (
            <div style={{ width: '100%', height: Math.max(260, chartData.length * 38 + 40) }}>
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={chartData} layout="vertical" margin={{ top: 4, right: 26, left: 8, bottom: 0 }}>
                  <CartesianGrid strokeDasharray="3 3" horizontal={false} />
                  <XAxis type="number" domain={[0, esCual ? 100 : 10]} tickFormatter={(v) => (esCual ? `${v}%` : String(v))} />
                  <YAxis type="category" dataKey="name" width={168} tick={{ fontSize: 11 }} />
                  <Tooltip formatter={(value: unknown) => [esCual ? `${value}% de logro` : `${Number(value).toFixed(1)} de promedio`, 'Resultado']} labelFormatter={(_l, payload) => (payload?.[0]?.payload?.full as string) ?? ''} />
                  <Bar dataKey="valor" fill="var(--primary)" radius={[0, 6, 6, 0]} maxBarSize={22} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>

        <div className="card card-pad">
          <div className="card-head">
            <div>
              <div className="card-title">Distribución por rubro</div>
              <div className="card-sub">Cómo se reparten las evaluaciones del grupo en cada rubro</div>
            </div>
          </div>
          {itemsConDatos === 0 ? (
            <div className="small muted">Aún no hay evaluaciones en este periodo.</div>
          ) : (
            <div className="stack" style={{ gap: 13 }}>
              {data.items.map((it) => {
                const total = it.distribucion.reduce((a, b) => a + b.cantidad, 0);
                return (
                  <div key={it.item_id}>
                    <div className="spread" style={{ marginBottom: 4, gap: 8 }}>
                      <div style={{ minWidth: 0 }}>
                        <div className="opp-name" title={it.nombre}>{it.nombre}</div>
                        <div className="tiny muted">{campoNombre(it.campo)} · {it.acreditable ? 'Acreditable' : 'No acreditable'}</div>
                      </div>
                      <strong style={{ fontSize: 13 }}>{esCual ? (it.pct_logro !== null ? `${it.pct_logro.toFixed(0)}% logro` : 'Sin datos') : (it.promedio !== null ? it.promedio.toFixed(1) : 'Sin datos')}</strong>
                    </div>
                    <div style={{ display: 'flex', height: 9, borderRadius: 99, overflow: 'hidden', background: 'var(--surface-3)' }}>
                      {total === 0 ? null : it.distribucion.map((s) => (
                        <div key={s.etiqueta} title={`${s.etiqueta}: ${s.cantidad}`} style={{ width: `${(s.cantidad / total) * 100}%`, background: s.color }} />
                      ))}
                    </div>
                    {total > 0 && (
                      <div className="row row-wrap" style={{ gap: 10, marginTop: 4 }}>
                        {it.distribucion.map((s) => (
                          <span key={s.etiqueta} className="tiny muted"><span className="legend-dot" style={{ background: s.color }} />{s.etiqueta}: {s.cantidad}</span>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <div className="card card-pad">
        <div className="card-head">
          <div>
            <div className="card-title"><UsersRound size={16} style={{ verticalAlign: -3, marginRight: 5 }} />Alumnos y acompañamiento</div>
            <div className="card-sub">Los alumnos en riesgo se muestran primero, con los motivos detectados. Toca un alumno para abrir su perfil.</div>
          </div>
          <span className="badge badge-amber">{enRiesgo} en riesgo</span>
        </div>
        {data.estudiantes.length === 0 ? (
          <div className="small muted">El grupo no tiene alumnos activos.</div>
        ) : (
          <div className="table-wrap">
            <table className="table compact" style={{ minWidth: 760 }}>
              <thead>
                <tr>
                  <th>Alumno(a)</th>
                  <th className="num">{esCual ? '% logro' : 'Promedio'}</th>
                  <th className="num">Asistencia</th>
                  <th>Estado</th>
                  <th>Motivos / áreas de oportunidad</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {data.estudiantes.map((e) => (
                  <tr key={e.student_id}>
                    <td>
                      <div className="student-name-cell">
                        <Avatar name={e.nombre} size="sm" />
                        <div className="nm"><strong>{e.nombre}</strong></div>
                      </div>
                    </td>
                    <td className="num"><strong>{esCual ? (e.pct_logro !== null ? `${e.pct_logro.toFixed(0)}%` : '—') : (e.promedio !== null ? e.promedio.toFixed(1) : '—')}</strong></td>
                    <td className="num">{e.asistencia_pct !== null ? `${e.asistencia_pct.toFixed(0)}%` : '—'}</td>
                    <td>
                      {e.en_riesgo ? <span className="badge badge-red"><AlertTriangle size={12} /> Acompañar</span> : <span className="badge badge-green"><CheckCircle2 size={12} /> En rango</span>}
                    </td>
                    <td className="small">{e.motivos.length ? e.motivos.join(' · ') : <span className="muted">Sin alertas con los criterios actuales</span>}</td>
                    <td className="right"><Link className="btn btn-soft btn-sm" to={`/alumnos/${e.student_id}`}>Ver perfil</Link></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      <p className="hint mt-3">
        <AlertTriangle size={13} style={{ verticalAlign: -2 }} /> La analítica es un apoyo para la reflexión docente. En preescolar y CAM no se usan promedios numéricos: se reporta el porcentaje de logro y se prioriza la retroalimentación cualitativa.
      </p>
    </div>
  );
}
