// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  AlertTriangle,
  ArrowRight,
  BarChart3,
  BookOpenCheck,
  CalendarCheck2,
  CheckCircle2,
  ChevronRight,
  ClipboardCheck,
  Clock3,
  FileBarChart2,
  FileText,
  GraduationCap,
  ListChecks,
  School,
  ShieldCheck,
  Sparkles,
  TrendingDown,
  UserRoundCheck,
  UsersRound,
} from 'lucide-react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Line,
  LineChart,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import { api } from '../api';
import { useAuth } from '../context';
import type { DashboardData } from '../types';
import { Avatar, EmptyState, LoadingBlock, Msg, PeriodTabs, cx } from '../components/ui';
import { campoNombre, currentPeriodo, fmtDate, todayISO } from '../utils';

function formatVal(v: number | null | undefined, unidad: string): string {
  if (v === null || v === undefined) return '—';
  return unidad === 'porcentaje' ? `${v.toFixed(0)}%` : v.toFixed(1);
}

export function DashboardPage() {
  const { session } = useAuth();
  if (!session) return null;
  if (session.user.rol === 'secretaria') return <SecretariaHome />;
  return <AcademicDashboard />;
}

function AcademicDashboard() {
  const { session } = useAuth();
  const navigate = useNavigate();
  const periods = session!.periods;
  const [periodo, setPeriodo] = useState(() => currentPeriodo(periods));
  const [data, setData] = useState<DashboardData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async (p: number) => {
    setLoading(true);
    setError(null);
    try {
      setData(await api<DashboardData>(`/api/dashboard?periodo=${p}`));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(periodo);
  }, [periodo, load]);

  const hoy = todayISO();
  const nombreCorto = session!.user.nombre.split(' ')[0] ?? session!.user.nombre;
  const esDirector = session!.user.rol === 'director' || session!.user.rol === 'subdirector';
  const tendenciaData = useMemo(() => {
    if (!data) return [];
    return [0, 1, 2].map((i) => {
      const row: Record<string, string | number | null> = { name: `P${i + 1}` };
      for (const t of data.tendencia) row[t.campo] = t.puntos[i] ?? null;
      return row;
    });
  }, [data]);
  const lineasConDatos = useMemo(() => {
    if (!data) return [];
    return data.campos.filter((c) => data.tendencia.some((t) => t.campo === c.clave && t.puntos.some((p) => p !== null)));
  }, [data]);

  return (
    <div className="page">
      <div className="dash-hero">
        <div>
          <h1>Cómo vamos</h1>
          <div className="dash-sub">
            {periodo === currentPeriodo(periods) ? `Hoy es ${fmtDate(hoy, { weekday: 'long', day: 'numeric', month: 'long' })}. ` : ''}
            {esDirector ? 'Panorama del plantel' : `Grupos de ${nombreCorto}`} · {session!.school.ciclo_escolar}
          </div>
        </div>
        <div className="dash-periods">
          <PeriodTabs periods={periods} value={periodo} onChange={setPeriodo} />
          <span className="tiny muted">
            {periods.find((p) => p.numero === periodo)?.inicio} a {periods.find((p) => p.numero === periodo)?.fin}
          </span>
        </div>
      </div>

      {loading && !data && <div className="card"><LoadingBlock label="Calculando el panorama del periodo…" /></div>}
      {error && <Msg kind="error">{error}</Msg>}

      {data && data.kpis.grupos_total === 0 && (
        <div className="card">
          <EmptyState
            icon={<School size={27} />}
            title={esDirector ? 'Aún no hay grupos activos' : 'Todavía no tienes grupos asignados'}
            text={
              esDirector
                ? 'Crea los grupos en la sección Grupos, asígnales docente y alumnos. En cuanto captures asistencia y calificaciones, este tablero mostrará el desempeño del plantel.'
                : 'Pide al director(a) que te asigne uno o más grupos. Cuando tengas alumnos y evaluaciones, aquí verás el panorama de tus grupos.'
            }
            action={esDirector ? <button type="button" className="btn btn-primary" onClick={() => navigate('/grupos')}><School size={16} /> Ir a Grupos</button> : undefined}
          />
        </div>
      )}

      {data && data.kpis.grupos_total > 0 && (
        <>
          <div className="kpi-grid">
            <div className="kpi-card kpi-prep">
              <div className="kpi-top">
                <div>
                  <div className="kpi-label">Preparar</div>
                  <div className="kpi-note">Grupos con docente y alumnos</div>
                </div>
                <div className="kpi-icon"><ListChecks size={18} /></div>
              </div>
              <div className="kpi-bottom">
                <div><span className="kpi-num">{data.kpis.grupos_listos}</span><span className="small"> / {data.kpis.grupos_total} grupos listos</span></div>
                <button type="button" className="kpi-go" onClick={() => navigate(esDirector ? '/grupos' : '/alumnos')}>Abrir <ChevronRight size={14} /></button>
              </div>
            </div>

            <div className="kpi-card kpi-cap">
              <div className="kpi-top">
                <div>
                  <div className="kpi-label">Capturar</div>
                  <div className="kpi-note">{data.periodo_nombre} · calificaciones y asistencia</div>
                </div>
                <div className="kpi-icon"><ClipboardCheck size={18} /></div>
              </div>
              <div>
                <div className="spread" style={{ marginBottom: 5 }}>
                  <span className="small strong">{data.kpis.captura_calificaciones_pct.toFixed(0)}% de calificaciones</span>
                  <span className="tiny">{data.kpis.sesiones_hoy} pase(s) hoy</span>
                </div>
                <div className="progress"><div className="progress-bar" style={{ width: `${Math.min(100, data.kpis.captura_calificaciones_pct)}%` }} /></div>
              </div>
              <div className="kpi-bottom">
                <span className="tiny">La asistencia se captura día a día.</span>
                <button type="button" className="kpi-go" onClick={() => navigate('/calificaciones')}>Calificar <ChevronRight size={14} /></button>
              </div>
            </div>

            <div className="kpi-card kpi-rev">
              <div className="kpi-top">
                <div>
                  <div className="kpi-label">Revisar</div>
                  <div className="kpi-note">Alertas y alumnos a acompañar</div>
                </div>
                <div className="kpi-icon" style={{ background: 'var(--surface)' }}><AlertTriangle size={18} /></div>
              </div>
              <div className="kpi-bottom">
                <div><span className="kpi-num">{data.kpis.alertas}</span><span className="small"> alerta(s)</span></div>
                <button type="button" className="kpi-go" onClick={() => document.getElementById('alertas')?.scrollIntoView({ behavior: 'smooth' })}>Ver <ChevronRight size={14} /></button>
              </div>
            </div>

            <div className="kpi-card kpi-ent">
              <div className="kpi-top">
                <div>
                  <div className="kpi-label">Entregar</div>
                  <div className="kpi-note">Reportes generados en este periodo</div>
                </div>
                <div className="kpi-icon"><FileBarChart2 size={18} /></div>
              </div>
              <div className="kpi-bottom">
                <div><span className="kpi-num">{data.kpis.reportes_periodo}</span><span className="small"> reporte(s)</span></div>
                <button type="button" className="kpi-go" onClick={() => navigate('/reportes')}>Reportes <ChevronRight size={14} /></button>
              </div>
            </div>
          </div>

          <div className="dash-grid">
            <div className="card matrix-card">
              <div className="card-head">
                <div>
                  <div className="card-title">Desempeño por grupo</div>
                  <div className="card-sub">
                    {data.unidad === 'porcentaje'
                      ? 'Porcentaje de evaluaciones en nivel Logrado o Destacado por campo formativo.'
                      : 'Promedio del periodo por campo formativo. Toca una celda para analizar el grupo.'}
                  </div>
                </div>
                <span className="badge badge-green">{data.periodo_nombre}</span>
              </div>
              <div className="matrix-scroll">
                <table className="matrix">
                  <thead>
                    <tr>
                      <th>Grupo</th>
                      {data.campos.map((c) => (
                        <th key={c.clave} title={c.nombre}>{c.corto}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {data.grupos.map((g) => (
                      <tr key={g.classroom_id}>
                        <td className="group-cell">
                          <strong>{g.nombre}</strong>
                          <span>{g.nivel_nombre} · {g.students_count} alumno{g.students_count === 1 ? '' : 's'}{g.asistencia_pct !== null ? ` · Asist. ${g.asistencia_pct.toFixed(0)}%` : ''}</span>
                        </td>
                        {g.celdas.map((cell) => (
                          <td key={cell.campo}>
                            <button
                              type="button"
                              className={cx('score-pill', `tone-${cell.tono}`)}
                              title={`${cell.corto}: ${cell.detalle}`}
                              onClick={() => navigate(`/grupos/${g.classroom_id}/analitica?periodo=${periodo}`)}
                            >
                              {cell.tono === 'bien' && <CheckCircle2 size={13} />}
                              {cell.texto}
                            </button>
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              <div className="matrix-foot">
                <span><span className="legend-dot" style={{ background: 'var(--tone-bien-bg)' }} /> Fortaleza</span>
                <span><span className="legend-dot" style={{ background: 'var(--tone-medio-bg)' }} /> En desarrollo</span>
                <span><span className="legend-dot" style={{ background: 'var(--tone-riesgo-bg)' }} /> Atención prioritaria</span>
                <span><span className="legend-dot" style={{ background: 'var(--tone-sin-bg)' }} /> Sin captura</span>
              </div>
            </div>

            <div className="card attention-card">
              <div className="card-head">
                <div>
                  <div className="card-title">A quién falta</div>
                  <div className="card-sub">Alumnos que requieren acompañamiento</div>
                </div>
                <span className="badge badge-amber">{data.a_quien_falta.length}</span>
              </div>
              {data.a_quien_falta.length === 0 ? (
                <div className="callout callout-success">
                  <CheckCircle2 size={18} />
                  <span>Con los datos capturados, no hay alumnos por debajo de las metas de asistencia o desempeño.</span>
                </div>
              ) : (
                <div className="attention-list">
                  {data.a_quien_falta.slice(0, 8).map((a) => (
                    <button type="button" key={a.student_id} className="attention-row" onClick={() => navigate(`/alumnos/${a.student_id}`)}>
                      <Avatar name={a.nombre} size="sm" />
                      <div className="who">
                        <strong>{a.nombre}</strong>
                        <span>{a.classroom_nombre} · {a.motivo}</span>
                      </div>
                      <div className={cx('val', !/Asistencia/.test(a.motivo) && 'warn')}>{a.valor}</div>
                    </button>
                  ))}
                </div>
              )}
              <div style={{ borderTop: '1px solid var(--border)', marginTop: 10, paddingTop: 10 }}>
                <button type="button" className="card-link" onClick={() => document.getElementById('alertas')?.scrollIntoView({ behavior: 'smooth' })}>
                  Ver todas las alertas <ArrowRight size={13} />
                </button>
              </div>
            </div>
          </div>

          <div className="chart-grid">
            <div className="card chart-card">
              <div className="card-head">
                <div>
                  <div className="card-title">Tendencia por campo formativo</div>
                  <div className="card-sub">{data.unidad === 'porcentaje' ? '% de logro por periodo' : 'Promedio por periodo'} · {esDirector ? 'plantel' : 'tus grupos'}</div>
                </div>
              </div>
              {lineasConDatos.length === 0 ? (
                <div className="empty-state" style={{ padding: '30px 10px' }}><BarChart3 size={26} className="muted" /><p>Aún no hay evaluaciones capturadas en ningún periodo.</p></div>
              ) : (
                <div className="chart-box">
                  <ResponsiveContainer width="100%" height="100%">
                    <LineChart data={tendenciaData} margin={{ top: 8, right: 12, left: -18, bottom: 0 }}>
                      <CartesianGrid strokeDasharray="3 3" vertical={false} />
                      <XAxis dataKey="name" />
                      <YAxis domain={[0, data.unidad === 'porcentaje' ? 100 : 10]} tickCount={6} />
                      <Tooltip formatter={(value: unknown, name: string) => [formatVal(value as number | null, data.unidad === 'porcentaje' ? 'porcentaje' : 'promedio'), name]} />
                      {lineasConDatos.map((c) => (
                        <Line key={c.clave} type="monotone" dataKey={c.clave} name={c.corto} stroke={c.color} strokeWidth={2.4} dot={{ r: 3.5 }} activeDot={{ r: 5 }} connectNulls />
                      ))}
                    </LineChart>
                  </ResponsiveContainer>
                </div>
              )}
              <div className="row row-wrap" style={{ gap: 10, marginTop: 4 }}>
                {lineasConDatos.map((c) => (
                  <span key={c.clave} className="tiny muted"><span className="legend-dot" style={{ background: c.color }} />{c.corto}</span>
                ))}
              </div>
            </div>

            <div className="card chart-card">
              <div className="card-head">
                <div>
                  <div className="card-title">Asistencia</div>
                  <div className="card-sub">Últimas 4 semanas · % de días asistidos</div>
                </div>
              </div>
              <div className="chart-box">
                <ResponsiveContainer width="100%" height="100%">
                  <BarChart data={data.asistencia_semanal} margin={{ top: 10, right: 6, left: -22, bottom: 0 }}>
                    <CartesianGrid strokeDasharray="3 3" vertical={false} />
                    <XAxis dataKey="etiqueta" />
                    <YAxis domain={[0, 100]} tickFormatter={(v) => `${v}%`} />
                    <Tooltip formatter={(value: unknown) => [value === null || value === undefined ? 'Sin datos' : `${Number(value).toFixed(1)}%`, 'Asistencia']} />
                    <ReferenceLine y={session!.school.alerta_asistencia} stroke="#e0a23a" strokeDasharray="4 4" label={{ value: `Meta ${session!.school.alerta_asistencia}%`, position: 'insideTopRight', fontSize: 10, fill: '#94560d' }} />
                    <Bar dataKey="porcentaje" fill="var(--primary)" radius={[7, 7, 0, 0]} maxBarSize={38} />
                  </BarChart>
                </ResponsiveContainer>
              </div>
              <div className="tiny muted">Verde: en rango · referencia: meta del plantel.</div>
            </div>

            <div className="card chart-card">
              <div className="card-head">
                <div>
                  <div className="card-title">Áreas de oportunidad</div>
                  <div className="card-sub">Rubros con resultados más bajos en {data.periodo_nombre.toLowerCase()}</div>
                </div>
                <TrendingDown size={18} style={{ color: 'var(--amber-fg)' }} />
              </div>
              {data.areas_oportunidad.length === 0 ? (
                <div className="empty-state" style={{ padding: '30px 10px' }}><Sparkles size={25} className="muted" /><p>Sin evaluaciones suficientes todavía.</p></div>
              ) : (
                <div className="opp-list">
                  {data.areas_oportunidad.slice(0, 6).map((o, i) => {
                    const frac = o.unidad === 'porcentaje' ? o.valor / 100 : o.valor / 10;
                    const color = frac >= 0.8 ? 'var(--mint-fg)' : frac >= 0.6 ? 'var(--amber-fg)' : 'var(--red-fg)';
                    return (
                      <div className="opp-item" key={`${o.classroom_id}-${o.item_nombre}-${i}`}>
                        <div className="opp-head">
                          <div style={{ minWidth: 0 }}>
                            <div className="opp-name" title={o.item_nombre}>{o.item_nombre}</div>
                            <div className="opp-meta">{o.classroom_nombre} · {campoNombre(o.campo)}</div>
                          </div>
                          <div className="row" style={{ gap: 8 }}>
                            <span className="opp-val" style={{ color }}>{o.unidad === 'porcentaje' ? `${o.valor.toFixed(0)}%` : o.valor.toFixed(1)}</span>
                          </div>
                        </div>
                        <div className="opp-bar"><div style={{ width: `${Math.max(3, Math.min(100, frac * 100))}%`, background: color }} /></div>
                      </div>
                    );
                  })}
                </div>
              )}
              <div className="tiny muted mt-2">Interpretación: resultados del periodo; en evaluación cualitativa se usa el % de logro.</div>
            </div>
          </div>

          <section id="alertas" className="card alerts-card" style={{ scrollMarginTop: 16 }}>
            <div className="card-head">
              <div>
                <div className="card-title">Alertas y acompañamiento</div>
                <div className="card-sub">Situaciones que conviene atender: asistencia, captura incompleta, grupos sin docente y alumnos que requieren apoyo.</div>
              </div>
              <span className="badge badge-amber">{data.alertas.length} alerta(s)</span>
            </div>
            {data.alertas.length === 0 ? (
              <div className="callout callout-success"><CheckCircle2 size={18} /><span>Todo en orden: no hay alertas con los criterios actuales.</span></div>
            ) : (
              <div className="alert-grid">
                {data.alertas.map((a, i) => (
                  <div key={i} className={cx('alert-item', a.severidad)}>
                    <span className="dot" />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <strong>{a.titulo}</strong>
                      <span>{a.detalle}</span>
                    </div>
                    {a.student_id ? (
                      <button type="button" className="go" title="Abrir perfil del alumno" onClick={() => navigate(`/alumnos/${a.student_id}`)}><ChevronRight size={17} /></button>
                    ) : a.classroom_id ? (
                      <button type="button" className="go" title="Abrir grupo" onClick={() => navigate(`/grupos/${a.classroom_id}/analitica?periodo=${periodo}`)}><ChevronRight size={17} /></button>
                    ) : null}
                  </div>
                ))}
              </div>
            )}
          </section>

          <p className="hint mt-3">
            <ShieldCheck size={13} style={{ verticalAlign: -2 }} /> El tablero es una herramienta de apoyo pedagógico. La evaluación del aprendizaje es competencia del personal docente (Acuerdo 10/09/23); no se muestran rankings públicos de alumnos.
          </p>
        </>
      )}
    </div>
  );
}

function SecretariaHome() {
  const { session } = useAuth();
  const navigate = useNavigate();
  return (
    <div className="page">
      <div className="page-head">
        <div>
          <h1>Panel de secretaría</h1>
          <div className="page-sub">Hola, {session!.user.nombre.split(' ')[0]}. Tu cuenta tiene acceso formal y limitado para consulta, inscripción y reportes de asistencia.</div>
        </div>
      </div>
      <div className="callout callout-info mb-2">
        <ShieldCheck size={18} />
        <div>
          <strong>Acceso autorizado por el director(a).</strong> Puedes inscribir alumnos y consultar su información general. No tienes acceso a
          calificaciones, reconocimiento facial, respaldos ni configuración. Cada acción queda registrada en la bitácora.
        </div>
      </div>
      <div className="report-grid">
        <button type="button" className="card report-card" style={{ textAlign: 'left' }} onClick={() => navigate('/alumnos')}>
          <div className="report-icon" style={{ background: 'var(--mint-bg)', color: 'var(--mint-fg)' }}><UsersRound size={20} /></div>
          <h3>Alumnos e inscripción</h3>
          <p>Consulta alumnos por grupo, revisa datos de tutor y registra nuevas inscripciones cuando el grupo esté activo.</p>
          <span className="card-link">Abrir alumnos <ArrowRight size={14} /></span>
        </button>
        <button type="button" className="card report-card" style={{ textAlign: 'left' }} onClick={() => navigate('/grupos')}>
          <div className="report-icon" style={{ background: 'var(--blue-bg)', color: 'var(--blue-fg)' }}><School size={20} /></div>
          <h3>Grupos y aulas</h3>
          <p>Consulta la organización del plantel: niveles, grados, docentes asignados y número de alumnos.</p>
          <span className="card-link">Ver grupos <ArrowRight size={14} /></span>
        </button>
        <button type="button" className="card report-card" style={{ textAlign: 'left' }} onClick={() => navigate('/reportes')}>
          <div className="report-icon" style={{ background: 'var(--amber-bg)', color: 'var(--amber-fg)' }}><FileText size={20} /></div>
          <h3>Reportes de asistencia</h3>
          <p>Genera listas de asistencia en PDF o Excel para el rango de fechas que necesites.</p>
          <span className="card-link">Ir a reportes <ArrowRight size={14} /></span>
        </button>
        <button type="button" className="card report-card" style={{ textAlign: 'left' }} onClick={() => navigate('/ayuda')}>
          <div className="report-icon" style={{ background: 'var(--lav-bg)', color: 'var(--lav-fg)' }}><GraduationCap size={20} /></div>
          <h3>Marco normativo y privacidad</h3>
          <p>Consulta las reglas de evaluación de la SEP y las medidas de protección de datos personales del alumnado.</p>
          <span className="card-link">Ver ayuda <ArrowRight size={14} /></span>
        </button>
      </div>
      <div className="row mt-3" style={{ gap: 8 }}>
        <span className="badge badge-gray"><CalendarCheck2 size={12} /> Ciclo {session!.school.ciclo_escolar}</span>
        <span className="badge badge-gray"><UserRoundCheck size={12} /> {ROL_LABEL_SEC(session!.user.rol)}</span>
        <span className="badge badge-gray"><Clock3 size={12} /> {session!.school.nombre}</span>
      </div>
    </div>
  );
}

function ROL_LABEL_SEC(_r: string): string {
  return 'Secretaría';
}
