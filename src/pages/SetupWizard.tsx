// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Building2,
  CheckCircle2,
  Copy,
  Download,
  GraduationCap,
  KeyRound,
  Leaf,
  ListChecks,
  RefreshCw,
  School,
  ShieldCheck,
  Sparkles,
  Trash2,
  UserPlus,
  UserRound,
  WifiOff,
} from 'lucide-react';
import { api, saveBlob } from '../api';
import type { AuthorityInitialCredential, AuthoritySetupInput, CatalogData, InitialCredential, Period, SchoolConfig, SetupResponse } from '../types';
import { CodeBox, CopyButton, LoadingBlock, Msg, Spinner, ThemeSwitcher, cx } from '../components/ui';
import { tipoPlantelLabel } from '../utils';

const STEP_LABELS = ['Bienvenida', 'Plantel', 'Modelo educativo', 'Ciclo y periodos', 'Custodia', 'Autoridades', 'Credenciales'];

function defaultCycle() {
  const now = new Date();
  const y = now.getFullYear();
  const m = now.getMonth() + 1;
  const startYear = m >= 8 ? y : y - 1;
  const inicio = `${startYear}-08-31`;
  const fin = `${startYear + 1}-07-09`;
  const periods: Period[] = [
    { numero: 1, nombre: 'Periodo 1', inicio, fin: `${startYear}-11-30` },
    { numero: 2, nombre: 'Periodo 2', inicio: `${startYear}-12-01`, fin: `${startYear + 1}-03-31` },
    { numero: 3, nombre: 'Periodo 3', inicio: `${startYear + 1}-04-01`, fin },
  ];
  return { ciclo: `${startYear}-${startYear + 1}`, inicio, fin, periods };
}

function initialSchool(): SchoolConfig {
  const c = defaultCycle();
  return {
    nombre: '',
    cct: '',
    turno: 'matutino',
    entidad: '',
    municipio: '',
    direccion: '',
    telefono: '',
    responsable: '',
    tipo_plantel: 'primaria',
    cam_tipo: null,
    modalidad: 'escolarizado',
    ciclo_escolar: c.ciclo,
    fecha_inicio: c.inicio,
    fecha_fin: c.fin,
    primaria_eval_mode: 'campos',
    face_enabled: true,
    face_threshold: 0.42,
    face_margin: 0.08,
    backup_auto: true,
    backup_dir: null,
    backup_keep: 30,
    alerta_asistencia: 80,
    auto_lock_minutes: 15,
  };
}

function buildCredentialsText(res: SetupResponse): string {
  const lines = [
    'AulaMX · Credenciales iniciales',
    `Plantel: ${res.school.nombre} (${res.school.cct})`,
    `Ciclo escolar: ${res.school.ciclo_escolar}`,
    '',
    'IMPORTANTE: estas contraseñas son de un solo uso. El programa pedirá cambiarlas en el primer inicio de sesión.',
    '',
  ];
  for (const c of res.credentials) {
    lines.push(`${c.nombre} (${c.rol})`);
    lines.push(`  Usuario: ${c.username}`);
    lines.push(`  Contraseña temporal: ${c.password}`);
    lines.push(`  ${c.nota}`);
    lines.push('');
  }
  if (res.authorities_created?.length) {
    lines.push('CUENTAS DE AUTORIDAD ESCOLAR (código de activación de un solo uso, sin caducidad):');
    for (const a of res.authorities_created) {
      lines.push(`${a.nombre} — ${a.cargo}`);
      lines.push(`  Usuario: ${a.username}`);
      lines.push(`  Código de activación: ${a.activation_code}`);
      lines.push('  Entrégalo impreso en sobre resellado; solo se guarda como hash y no se volverá a mostrar.');
      lines.push('');
    }
    lines.push('La autoridad activa su contraseña desde su equipo en la red local cuando la base esté desbloqueada.');
    lines.push('No tiene llave de la base ni acceso al portal académico.');
    lines.push('');
  }
  if (res.custody_import_code) {
    lines.push('CÓDIGO DE IMPORTACIÓN PARA LA APP CUSTODIA (dispositivo separado):');
    lines.push(res.custody_import_code);
    lines.push('');
    lines.push('Ejecuta en el dispositivo de custodia: aulamx-custodian import');
    lines.push('y pega el código. Guarda después el archivo de custodia en un lugar seguro.');
  }
  return lines.join('\n');
}

export function SetupWizard({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [catalog, setCatalog] = useState<CatalogData | null>(null);
  const [checking, setChecking] = useState(true);
  const [canSetup, setCanSetup] = useState(true);
  const [health, setHealth] = useState<{ needs_setup: boolean; local?: boolean; lan_url?: string | null } | null>(null);
  const [school, setSchool] = useState<SchoolConfig>(initialSchool);
  const [periods, setPeriods] = useState<Period[]>(() => defaultCycle().periods);
  const [enrollmentCode, setEnrollmentCode] = useState('');
  const [skipCustody, setSkipCustody] = useState(false);
  const [authorities, setAuthorities] = useState<AuthoritySetupInput[]>([{ username: '', nombre: '', cargo: '' }]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<SetupResponse | null>(null);

  useEffect(() => {
    (async () => {
      try {
        const [st, cat] = await Promise.all([
          api<{ needs_setup: boolean; local?: boolean; can_setup?: boolean; lan_url?: string | null }>('/api/setup/status', { silent401: true }),
          api<CatalogData>('/api/catalog', { silent401: true }),
        ]);
        setHealth(st);
        setCanSetup(!!st.can_setup);
        setCatalog(cat);
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setChecking(false);
      }
    })();
  }, []);

  const patch = (p: Partial<SchoolConfig>) => setSchool((s) => ({ ...s, ...p }));

  const setCycle = (ciclo: string) => {
    // Si el usuario cambia el ciclo, recalcular fechas sugeridas solo si aún no las edita manualmente.
    const m = /^(\d{4})-(\d{4})$/.exec(ciclo.trim());
    if (!m) {
      patch({ ciclo_escolar: ciclo });
      return;
    }
    const y = Number(m[1]);
    const y2 = Number(m[2]);
    patch({
      ciclo_escolar: ciclo,
      fecha_inicio: `${y}-08-31`,
      fecha_fin: `${y2}-07-09`,
    });
    setPeriods([
      { numero: 1, nombre: 'Periodo 1', inicio: `${y}-08-31`, fin: `${y}-11-30` },
      { numero: 2, nombre: 'Periodo 2', inicio: `${y}-12-01`, fin: `${y2}-03-31` },
      { numero: 3, nombre: 'Periodo 3', inicio: `${y2}-04-01`, fin: `${y2}-07-09` },
    ]);
  };

  const chooseTipo = (tipo: SchoolConfig['tipo_plantel']) => {
    if (tipo !== 'cam') patch({ tipo_plantel: tipo, cam_tipo: null });
    else patch({ tipo_plantel: 'cam', cam_tipo: school.cam_tipo ?? 'basico' });
  };

  const evalResumen = useMemo(() => {
    if (!school.tipo_plantel) return '';
    if (school.tipo_plantel === 'preescolar') return 'Preescolar (Fase 2): evaluación cualitativa por los cuatro campos formativos, sin calificaciones numéricas.';
    if (school.tipo_plantel === 'secundaria') return 'Secundaria (Fase 6): escala numérica de 5 a 10 por disciplina; los resultados se agrupan en los cuatro campos formativos.';
    if (school.tipo_plantel === 'primaria') {
      return school.primaria_eval_mode === 'asignaturas'
        ? 'Primaria (Fases 3 a 5): boleta oficial por campos formativos; el docente captura y consulta el desglose por asignaturas.'
        : 'Primaria (Fases 3 a 5): boleta y captura por campos formativos. 1.º se evalúa de 6 a 10; 2.º a 6.º, de 5 a 10.';
    }
    return school.cam_tipo === 'laboral'
      ? 'CAM Laboral: evaluación cualitativa centrada en talleres de formación para la vida y el trabajo, con PCA por alumno.'
      : 'CAM: evaluación cualitativa por campos formativos y/o talleres, con Propuesta Curricular Adaptada (PCA) para cada alumno.';
  }, [school.tipo_plantel, school.primaria_eval_mode, school.cam_tipo]);

  const validateStep = (): string | null => {
    if (step === 1) {
      if (!school.nombre.trim()) return 'Escribe el nombre del plantel.';
      if (!school.cct.trim()) return 'La CCT es obligatoria.';
      if (!school.entidad.trim() || !school.municipio.trim()) return 'Indica entidad federativa y municipio.';
    }
    if (step === 2) {
      if (school.tipo_plantel === 'cam' && !school.cam_tipo) return 'Selecciona el tipo de CAM.';
      if (school.tipo_plantel === 'cam' && school.cam_tipo === 'laboral') {
        // correcto: solo formación para el trabajo
      }
    }
    if (step === 3) {
      if (!/^\d{4}-\d{4}$/.test(school.ciclo_escolar.trim())) return 'El ciclo escolar debe tener el formato 2026-2027.';
      if (!school.fecha_inicio || !school.fecha_fin) return 'Indica las fechas de inicio y fin del ciclo.';
      if (school.fecha_inicio >= school.fecha_fin) return 'La fecha de inicio debe ser anterior a la de fin.';
      for (const p of periods) {
        if (!p.inicio || !p.fin) return `Completa las fechas del ${p.nombre}.`;
        if (p.inicio > p.fin) return `El ${p.nombre} termina antes de iniciar.`;
      }
    }
    if (step === 4 && !skipCustody) {
      const code = enrollmentCode.trim();
      if (!code) return 'Pega el código de inscripción de la app custodia o marca la casilla para configurarla después.';
      if (!/^AMXE1\.[a-z0-9]+\.[A-Z2-7]+$/.test(code)) return 'El código de inscripción no tiene el formato esperado (AMXE1.…).';
    }
    if (step === 5) {
      if (authorities.length < 1 || authorities.length > 3) return 'Registra de 1 a 3 cuentas de autoridad escolar.';
      const seen = new Set<string>();
      for (let i = 0; i < authorities.length; i++) {
        const a = authorities[i];
        const u = a.username.trim().toLowerCase();
        if (!a.nombre.trim()) return `Escribe el nombre completo de la autoridad ${i + 1}.`;
        if (!a.cargo.trim()) return `Indica el cargo de la autoridad ${i + 1}.`;
        if (!/^[a-z0-9._-]{3,32}$/.test(u)) return `El usuario de la autoridad ${i + 1} debe tener de 3 a 32 caracteres: minúsculas, números, punto, guion o guion bajo.`;
        if (['director', 'docente', 'secretaria'].includes(u)) return `El usuario "${u}" está reservado para una cuenta base; elige otro para la autoridad ${i + 1}.`;
        if (seen.has(u)) return `El usuario "${u}" está repetido entre las autoridades.`;
        seen.add(u);
      }
    }
    return null;
  };

  const next = () => {
    const err = validateStep();
    if (err) {
      setError(err);
      return;
    }
    setError(null);
    setStep((s) => Math.min(6, s + 1));
  };

  const submit = async () => {
    const v = validateStep();
    if (v) {
      setError(v);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await api<SetupResponse>('/api/setup', {
        method: 'POST',
        body: {
          school: { ...school, nombre: school.nombre.trim(), cct: school.cct.trim().toUpperCase() },
          periods,
          custodian_enrollment_code: skipCustody ? null : enrollmentCode.trim(),
          authorities: authorities.map((a) => ({ username: a.username.trim().toLowerCase(), nombre: a.nombre.trim(), cargo: a.cargo.trim() })),
        },
        silent401: true,
      });
      setResult(res);
      setStep(6);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const downloadCreds = () => {
    if (!result) return;
    const blob = new Blob([buildCredentialsText(result)], { type: 'text/plain;charset=utf-8' });
    saveBlob(blob, `aulamx-credenciales-iniciales-${result.vault_id}.txt`);
  };

  if (checking) {
    return (
      <div className="setup-shell">
        <div className="loading-block" style={{ flex: 1 }}>
          <Spinner /> Preparando la configuración inicial…
        </div>
      </div>
    );
  }

  if (!canSetup) {
    return (
      <div className="auth-page">
        <div className="auth-side">
          <div className="row">
            <div className="brand-mark"><Leaf size={20} /></div>
            <div><div className="brand-name">AulaMX</div><div className="brand-sub">Control escolar offline</div></div>
          </div>
          <div className="auth-hero">
            <h1>La configuración inicial se realiza en el equipo anfitrión.</h1>
            <p>Por seguridad, la creación de la base cifrada y las cuentas iniciales solo puede hacerse localmente en el equipo que resguardará los datos.</p>
          </div>
        </div>
        <div className="auth-main">
          <div className="auth-card">
            <h2>Este equipo no es el anfitrión</h2>
            <p className="lead">Abre AulaMX directamente en el equipo donde instalarás el servidor local. Si ya fue configurado, un docente, subdirector(a) o director(a) puede iniciar sesión para desbloquear la base, ya sea en ese equipo o desde la red local.</p>
            {health?.lan_url && <div className="callout callout-info mt-2"><ShieldCheck size={18} /><span>Dirección LAN del anfitrión: <code>{health.lan_url}</code></span></div>}
            <div className="auth-top-tools"><ThemeSwitcher align="right" buttonClass="icon-btn" /></div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="setup-shell">
      <div className="setup-top">
        <div className="row">
          <div className="brand-mark"><Leaf size={20} /></div>
          <div>
            <div className="brand-name">AulaMX</div>
            <div className="brand-sub" style={{ color: 'var(--muted)' }}>Configuración inicial · sin conexión a internet</div>
          </div>
        </div>
        <div className="row">
          <span className="badge badge-green"><WifiOff size={12} /> 100 % local</span>
          <ThemeSwitcher align="right" buttonClass="icon-btn" />
        </div>
      </div>
      <div className="setup-wrap">
        <div className="setup-intro">
          <h1>Configuremos su escuela</h1>
          <p>
            Estas decisiones definen los campos formativos, las escalas de evaluación y las boletas. El tipo de plantel y el ciclo
            escolar no podrán cambiarse después; el resto sí podrá ajustarse en Configuración.
          </p>
        </div>
        <div className="setup-steps" aria-label="Pasos de configuración">
          {STEP_LABELS.map((label, i) => (
            <div key={label} className={cx('setup-step', step === i && 'active', step > i && 'done')}>
              <span className="n">{step > i ? <CheckCircle2 size={14} /> : i + 1}</span>
              {label}
            </div>
          ))}
        </div>

        <div className="setup-card">
          {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

          {step === 0 && (
            <div>
              <h2>Bienvenido a AulaMX</h2>
              <p className="sub">Control de asistencia y calificaciones para escuelas de educación básica en México, diseñado para funcionar sin internet.</p>
              <div className="choice-grid">
                <InfoFeature icon={<WifiOff size={19} />} title="Todo queda en la escuela" text="La base de datos, los modelos de reconocimiento facial y la interfaz viven en el equipo anfitrión y en la red local. Nada se envía a internet." />
                <InfoFeature icon={<ShieldCheck size={19} />} title="Cifrado y roles" text="La base se cifra con SQLCipher. Docentes, director y secretaría tienen permisos distintos; las acciones sensibles quedan auditadas." />
                <InfoFeature icon={<GraduationCap size={19} />} title="Preescolar, primaria, secundaria y CAM" text="Cada plantel configura su modelo conforme al Plan de Estudio 2022 y al Acuerdo 10/09/23, con boletas y reportes adaptados." />
                <InfoFeature icon={<KeyRound size={19} />} title="Llave maestra de 24 horas" text="Los respaldos y la extracción de la base se protegen con una llave que se genera en otro dispositivo mediante la app custodia." />
              </div>
              {catalog && (
                <div className="callout callout-info mt-3">
                  <Sparkles size={18} />
                  <div>
                    <strong>Antes de iniciar:</strong> ten a la mano el nombre y CCT del plantel, las fechas del ciclo escolar y, si ya la
                    preparaste, la app <strong>aulamx-custodian</strong> inicializada en otro dispositivo.
                  </div>
                </div>
              )}
              <div className="setup-nav">
                <span />
                <button type="button" className="btn btn-primary btn-lg" onClick={next}>Comenzar configuración <ArrowRight size={17} /></button>
              </div>
            </div>
          )}

          {step === 1 && (
            <div>
              <h2>Datos del plantel</h2>
              <p className="sub">Aparecerán en boletas, reportes y en la cabecera de la aplicación.</p>
              <div className="form-grid">
                <div className="field span-2">
                  <label>Nombre del plantel *</label>
                  <input className="input" value={school.nombre} onChange={(e) => patch({ nombre: e.target.value })} placeholder="Ej. Escuela Primaria Benito Juárez" />
                </div>
                <div className="field">
                  <label>Clave de Centro de Trabajo (CCT) *</label>
                  <input className="input" value={school.cct} onChange={(e) => patch({ cct: e.target.value.toUpperCase() })} placeholder="09DPR1234X" />
                </div>
                <div className="field">
                  <label>Turno</label>
                  <select className="select" value={school.turno} onChange={(e) => patch({ turno: e.target.value })}>
                    {(catalog?.turnos ?? []).map((t) => <option key={t.id} value={t.id}>{t.nombre}</option>)}
                  </select>
                </div>
                <div className="field">
                  <label>Entidad federativa *</label>
                  <input className="input" value={school.entidad} onChange={(e) => patch({ entidad: e.target.value })} placeholder="Ej. Ciudad de México" />
                </div>
                <div className="field">
                  <label>Municipio o alcaldía *</label>
                  <input className="input" value={school.municipio} onChange={(e) => patch({ municipio: e.target.value })} placeholder="Ej. Benito Juárez" />
                </div>
                <div className="field span-2">
                  <label>Domicilio</label>
                  <input className="input" value={school.direccion} onChange={(e) => patch({ direccion: e.target.value })} placeholder="Calle, número, colonia, C.P." />
                </div>
                <div className="field">
                  <label>Teléfono</label>
                  <input className="input" value={school.telefono} onChange={(e) => patch({ telefono: e.target.value })} placeholder="55 0000 0000" />
                </div>
                <div className="field">
                  <label>Responsable o director(a)</label>
                  <input className="input" value={school.responsable} onChange={(e) => patch({ responsable: e.target.value })} placeholder="Nombre completo" />
                </div>
              </div>
              <div className="setup-nav">
                <button type="button" className="btn btn-secondary" onClick={() => setStep(0)}><ArrowLeft size={16} /> Atrás</button>
                <button type="button" className="btn btn-primary" onClick={next}>Continuar <ArrowRight size={16} /></button>
              </div>
            </div>
          )}

          {step === 2 && (
            <div>
              <h2>Modelo educativo</h2>
              <p className="sub">Define cómo se organizan los grupos, los campos formativos, las asignaturas y la evaluación.</p>
              <h3 className="sec">Tipo de plantel</h3>
              <div className="choice-grid">
                {(catalog?.tipos_plantel ?? []).map((t) => (
                  <button type="button" key={t.id} className={cx('choice-card', school.tipo_plantel === t.id && 'selected')} onClick={() => chooseTipo(t.id as SchoolConfig['tipo_plantel'])}>
                    <div className="cc-head">
                      <strong>{t.nombre}</strong>
                      <span className="cc-icon">{t.id === 'cam' ? <UserRound size={17} /> : t.id === 'preescolar' ? <Sparkles size={17} /> : t.id === 'primaria' ? <School size={17} /> : <GraduationCap size={17} />}</span>
                    </div>
                    <span>{t.descripcion}</span>
                  </button>
                ))}
              </div>

              {school.tipo_plantel === 'cam' && (
                <>
                  <h3 className="sec">Tipo de Centro de Atención Múltiple</h3>
                  <div className="choice-grid">
                    {(catalog?.cam_tipos ?? []).map((t) => (
                      <button type="button" key={t.id} className={cx('choice-card', school.cam_tipo === t.id && 'selected')} onClick={() => patch({ cam_tipo: t.id as SchoolConfig['cam_tipo'] })}>
                        <strong>{t.nombre}</strong>
                        <span>{t.descripcion}</span>
                      </button>
                    ))}
                  </div>
                  <div className="hint mt-1">En CAM la evaluación es siempre cualitativa y cada alumno cuenta con PCA. Los talleres se agregan al crear cada aula.</div>
                </>
              )}

              <h3 className="sec">Modalidad</h3>
              <div className="choice-grid" style={{ gridTemplateColumns: 'repeat(3, minmax(0, 1fr))' }}>
                {(catalog?.modalidades ?? []).map((m) => (
                  <button type="button" key={m.id} className={cx('choice-card', school.modalidad === m.id && 'selected')} onClick={() => patch({ modalidad: m.id })}>
                    <strong>{m.nombre}</strong>
                    <span>{m.id === 'escolarizado' ? 'Grupos con horario y asistencia regular.' : m.id === 'no_escolarizado' ? 'Atención sin grupo escolarizado.' : 'Combinación de ambas.'}</span>
                  </button>
                ))}
              </div>

              {school.tipo_plantel === 'primaria' && (
                <>
                  <h3 className="sec">Esquema de evaluación y captura en primaria</h3>
                  <div className="choice-grid">
                    <button type="button" className={cx('choice-card', school.primaria_eval_mode === 'campos' && 'selected')} onClick={() => patch({ primaria_eval_mode: 'campos' })}>
                      <strong>Por campos formativos (oficial)</strong>
                      <span>El docente captura una calificación por cada uno de los cuatro campos formativos, tal como se informa en la boleta.</span>
                    </button>
                    <button type="button" className={cx('choice-card', school.primaria_eval_mode === 'asignaturas' && 'selected')} onClick={() => patch({ primaria_eval_mode: 'asignaturas' })}>
                      <strong>Desglose por asignaturas</strong>
                      <span>El docente captura por asignatura; AulaMX calcula el promedio de cada campo formativo para la boleta y el tablero.</span>
                    </button>
                  </div>
                </>
              )}

              <div className="callout callout-info mt-3">
                <ListChecks size={18} />
                <div><strong>{tipoPlantelLabel(school.tipo_plantel, school.cam_tipo)}.</strong> {evalResumen}</div>
              </div>

              <div className="setup-nav">
                <button type="button" className="btn btn-secondary" onClick={() => setStep(1)}><ArrowLeft size={16} /> Atrás</button>
                <button type="button" className="btn btn-primary" onClick={next}>Continuar <ArrowRight size={16} /></button>
              </div>
            </div>
          )}

          {step === 3 && (
            <div>
              <h2>Ciclo escolar y periodos de evaluación</h2>
              <p className="sub">El Acuerdo 10/09/23 establece tres periodos de evaluación. Ajusta las fechas al calendario de tu escuela.</p>
              <div className="form-grid form-grid-3">
                <div className="field">
                  <label>Ciclo escolar *</label>
                  <input className="input" value={school.ciclo_escolar} onChange={(e) => setCycle(e.target.value)} placeholder="2026-2027" />
                </div>
                <div className="field">
                  <label>Inicio de clases *</label>
                  <input className="input" type="date" value={school.fecha_inicio} onChange={(e) => patch({ fecha_inicio: e.target.value, ciclo_escolar: school.ciclo_escolar })} />
                </div>
                <div className="field">
                  <label>Fin del ciclo *</label>
                  <input className="input" type="date" value={school.fecha_fin} onChange={(e) => patch({ fecha_fin: e.target.value })} />
                </div>
              </div>
              <h3 className="sec">Periodos</h3>
              {periods.map((p, i) => (
                <div className="period-row" key={p.numero}>
                  <div className="field">
                    <label>Nombre del periodo {p.numero}</label>
                    <input className="input" value={p.nombre} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, nombre: e.target.value } : x)))} />
                  </div>
                  <div className="field">
                    <label>Inicio</label>
                    <input className="input" type="date" value={p.inicio} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, inicio: e.target.value } : x)))} />
                  </div>
                  <div className="field">
                    <label>Fin</label>
                    <input className="input" type="date" value={p.fin} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, fin: e.target.value } : x)))} />
                  </div>
                </div>
              ))}
              <div className="hint mt-1">Los reportes de boletas muestran los tres periodos; el tablero permite elegir cualquiera de ellos. Las fechas se pueden modificar después.</div>
              <div className="setup-nav">
                <button type="button" className="btn btn-secondary" onClick={() => setStep(2)}><ArrowLeft size={16} /> Atrás</button>
                <button type="button" className="btn btn-primary" onClick={next}>Continuar <ArrowRight size={16} /></button>
              </div>
            </div>
          )}

          {step === 4 && (
            <div>
              <h2>Custodia de la llave maestra</h2>
              <p className="sub">La base se cifra con una llave que solo puede recuperarse mediante una segunda aplicación instalada en otro dispositivo. Sin ella no se pueden restaurar respaldos ni extraer la base.</p>
              <div className="choice-grid" style={{ gridTemplateColumns: '1fr' }}>
                <div className="callout callout-info">
                  <KeyRound size={18} />
                  <div>
                    <strong>Cómo preparar la app custodia (solo una vez, en el otro dispositivo):</strong>
                    <ol style={{ margin: '6px 0 0', paddingLeft: 18 }}>
                      <li>Instala el binario <code>aulamx-custodian</code> en una USB o equipo resguardado por el director.</li>
                      <li>Ejecuta <code>aulamx-custodian init</code> y define una contraseña maestra.</li>
                      <li>Copia el <strong>código de inscripción</strong> que muestra (empieza con <code>AMXE1.</code>) y pégalo aquí.</li>
                      <li>Al crear la instalación, AulaMX te dará un <strong>código de importación</strong>; pégalo en la custodia con <code>aulamx-custodian import</code>.</li>
                    </ol>
                  </div>
                </div>
              </div>
              <div className="field mt-2">
                <label>Código de inscripción de la custodia</label>
                <textarea
                  className="textarea code-box"
                  style={{ minHeight: 68, fontSize: 12.5 }}
                  placeholder="AMXE1.…"
                  value={enrollmentCode}
                  onChange={(e) => setEnrollmentCode(e.target.value.trim())}
                  disabled={skipCustody}
                  spellCheck={false}
                  autoCapitalize="off"
                  autoCorrect="off"
                />
              </div>
              <label className="checkbox-row mt-2">
                <input type="checkbox" checked={skipCustody} onChange={(e) => setSkipCustody(e.target.checked)} />
                <span>
                  Configurar la custodia después (no recomendado). Podrás inscribirla más adelante en <strong>Respaldos</strong>, pero
                  hasta entonces no se podrán restaurar respaldos en un equipo nuevo ni extraer la base con llave maestra.
                </span>
              </label>
              <div className="setup-nav">
                <button type="button" className="btn btn-secondary" onClick={() => setStep(3)} disabled={busy}><ArrowLeft size={16} /> Atrás</button>
                <button type="button" className="btn btn-primary" onClick={next} disabled={busy}>
                  Continuar a autoridades <ArrowRight size={16} />
                </button>
              </div>
            </div>
          )}

          {step === 5 && (
            <div>
              <h2>Cuentas de autoridad escolar</h2>
              <p className="sub">
                Registra de 1 a 3 cuentas de autoridad (supervisión, jefatura de sector o servicio con funciones de autoridad). No son
                parte del personal académico y no tendrán acceso al portal general ni a la llave de la base.
              </p>
              <div className="callout callout-info">
                <ShieldCheck size={18} />
                <div>
                  <strong>Cómo funcionan.</strong> Cada cuenta recibe un código de activación de un solo uso que no caduca por tiempo y
                  solo se guarda como hash. La autoridad activará su contraseña desde su equipo en la red local cuando la base esté
                  desbloqueada. Sus actos (asignar o restituir director(a), gestionar autoridades) exigen <strong>dos testigos activos</strong>{' '}
                  con credenciales propias. Las cuentas de autoridad no usan biometría ni aplicación de autenticación.
                </div>
              </div>
              <div className="stack mt-3" style={{ gap: 12 }}>
                {authorities.map((a, i) => (
                  <div key={i} className="card card-pad" style={{ background: 'var(--surface-2)' }}>
                    <div className="spread" style={{ marginBottom: 8 }}>
                      <strong>Autoridad {i + 1}</strong>
                      {authorities.length > 1 && (
                        <button type="button" className="btn btn-ghost btn-sm" onClick={() => setAuthorities((xs) => xs.filter((_, idx) => idx !== i))} disabled={busy}>
                          <Trash2 size={14} /> Quitar
                        </button>
                      )}
                    </div>
                    <div className="form-grid form-grid-3">
                      <div className="field">
                        <label>Nombre completo *</label>
                        <input
                          className="input"
                          value={a.nombre}
                          maxLength={120}
                          placeholder="Nombre y apellidos"
                          onChange={(e) => setAuthorities((xs) => xs.map((x, idx) => (idx === i ? { ...x, nombre: e.target.value } : x)))}
                          disabled={busy}
                        />
                      </div>
                      <div className="field">
                        <label>Cargo *</label>
                        <input
                          className="input"
                          value={a.cargo}
                          maxLength={80}
                          placeholder="Ej. Supervisora de zona"
                          onChange={(e) => setAuthorities((xs) => xs.map((x, idx) => (idx === i ? { ...x, cargo: e.target.value } : x)))}
                          disabled={busy}
                        />
                      </div>
                      <div className="field">
                        <label>Usuario *</label>
                        <input
                          className="input"
                          value={a.username}
                          maxLength={32}
                          placeholder="Ej. autoridad.zona"
                          autoCapitalize="none"
                          spellCheck={false}
                          onChange={(e) => setAuthorities((xs) => xs.map((x, idx) => (idx === i ? { ...x, username: e.target.value.toLowerCase().replace(/\s/g, '') } : x)))}
                          disabled={busy}
                        />
                      </div>
                    </div>
                  </div>
                ))}
              </div>
              {authorities.length < 3 && (
                <button
                  type="button"
                  className="btn btn-secondary mt-2"
                  onClick={() => setAuthorities((xs) => [...xs, { username: '', nombre: '', cargo: '' }])}
                  disabled={busy}
                >
                  <UserPlus size={16} /> Agregar otra autoridad ({authorities.length}/3)
                </button>
              )}
              <div className="hint mt-2">
                Los códigos de activación se mostrarán una sola vez al crear la instalación. Imprímelos y entrégalos en sobre resellado;
                si se extravían, otra autoridad puede regenerarlos con dos testigos.
              </div>
              <div className="setup-nav">
                <button type="button" className="btn btn-secondary" onClick={() => setStep(4)} disabled={busy}><ArrowLeft size={16} /> Atrás</button>
                <button type="button" className="btn btn-primary" onClick={() => void submit()} disabled={busy}>
                  {busy ? <Spinner size={16} /> : <ShieldCheck size={16} />} {busy ? 'Creando instalación…' : 'Revisar y crear instalación'} {!busy && <ArrowRight size={16} />}
                </button>
              </div>
            </div>
          )}

          {step === 6 && result && (
            <div>
              <div className="row" style={{ alignItems: 'flex-start', gap: 12 }}>
                <div className="report-icon" style={{ background: 'var(--mint-bg)', color: 'var(--mint-fg)', width: 44, height: 44 }}>
                  <CheckCircle2 size={22} />
                </div>
                <div>
                  <h2 style={{ marginBottom: 2 }}>Instalación creada</h2>
                  <p className="sub" style={{ marginBottom: 0 }}>Guarda estas credenciales ahora. Por seguridad, las contraseñas temporales no se pueden volver a mostrar.</p>
                </div>
              </div>

              <div className="callout callout-warn mt-3">
                <AlertTriangle size={18} />
                <div>
                  <strong>Se pedirá cambiar cada contraseña en el primer inicio de sesión.</strong> La cuenta de secretaría se crea
                  inactiva: el director la activa con vigencia cuando se autorice formalmente su acceso.
                </div>
              </div>

              <div className="stack mt-2" style={{ gap: 9 }}>
                {result.credentials.map((c) => (
                  <CredentialCard key={c.username} cred={c} />
                ))}
              </div>

              {result.authorities_created?.length > 0 && (
                <div className="mt-3">
                  <h3 className="sec"><ShieldCheck size={16} style={{ verticalAlign: -3 }} /> Cuentas de autoridad escolar</h3>
                  <div className="callout callout-warn">
                    <AlertTriangle size={18} />
                    <div>
                      <strong>Guarda ahora los códigos de activación.</strong> Son de un solo uso, no caducan por tiempo y solo se almacenan
                      como hash: no se pueden volver a mostrar. La autoridad los usará una sola vez para definir su contraseña desde su
                      equipo en la red local, con la base desbloqueada.
                    </div>
                  </div>
                  <div className="stack mt-2" style={{ gap: 9 }}>
                    {result.authorities_created.map((a) => (
                      <AuthorityCredentialCard key={a.username} auth={a} />
                    ))}
                  </div>
                </div>
              )}

              {result.custody_import_code && (
                <div className="mt-3">
                  <h3 className="sec" style={{ marginTop: 4 }}><ShieldCheck size={16} style={{ verticalAlign: -3 }} /> Código de importación para la app custodia</h3>
                  <CodeBox text={result.custody_import_code} label="Código de importación" />
                  <div className="hint mt-1">
                    En el dispositivo de custodia ejecuta <code>aulamx-custodian import</code>, pega este código cuando lo pida y conserva el archivo de custodia en un lugar seguro. Este código no vuelve a mostrarse.
                  </div>
                </div>
              )}

              <div className="row row-wrap mt-3">
                <button type="button" className="btn btn-secondary" onClick={downloadCreds}><Download size={16} /> Descargar credenciales (.txt)</button>
              </div>

              <div className="callout callout-info mt-3">
                <Building2 size={18} />
                <div>
                  <strong>{result.school.nombre}</strong> · {tipoPlantelLabel(result.school.tipo_plantel, result.school.cam_tipo)} · Ciclo {result.school.ciclo_escolar}. La base de datos cifrada ya está activa en este equipo.
                </div>
              </div>

              <div className="setup-nav">
                <span />
                <button type="button" className="btn btn-primary btn-lg" onClick={onDone}>Ya guardé mis credenciales, ir al inicio de sesión <ArrowRight size={17} /></button>
              </div>
            </div>
          )}

          {step === 6 && !result && (
            <div className="loading-block"><Spinner /> Creando la instalación…</div>
          )}
        </div>
      </div>
    </div>
  );
}

function InfoFeature({ icon, title, text }: { icon: React.ReactNode; title: string; text: string }) {
  return (
    <div className="card card-pad" style={{ padding: '15px 16px' }}>
      <div className="report-icon" style={{ background: 'var(--primary-soft)', color: 'var(--primary)', marginBottom: 9 }}>{icon}</div>
      <strong style={{ display: 'block', fontSize: 14.2, marginBottom: 4 }}>{title}</strong>
      <span className="small muted" style={{ lineHeight: 1.5 }}>{text}</span>
    </div>
  );
}

function CredentialCard({ cred }: { cred: InitialCredential }) {
  return (
    <div className="cred-card">
      <Avatar role={cred.rol} />
      <div className="who">
        <strong>{cred.nombre} <span className="badge badge-gray" style={{ marginLeft: 4 }}>{cred.username}</span></strong>
        <span>{cred.nota}</span>
      </div>
      <div className="cred-pass">{cred.password}</div>
      <CopyButton text={cred.password} label="Copiar" />
    </div>
  );
}

function AuthorityCredentialCard({ auth }: { auth: AuthorityInitialCredential }) {
  return (
    <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
      <div className="spread row-wrap" style={{ alignItems: 'flex-start' }}>
        <div>
          <strong style={{ fontSize: 14.5 }}>{auth.nombre}</strong>
          <div className="small muted">{auth.cargo} · @{auth.username}</div>
        </div>
        <span className="badge badge-lav"><ShieldCheck size={12} /> Autoridad escolar</span>
      </div>
      <div className="mt-2">
        <div className="field-label" style={{ marginBottom: 5 }}>Código de activación (un solo uso, sin caducidad)</div>
        <CodeBox text={auth.activation_code} />
      </div>
      <div className="row row-wrap mt-1">
        <CopyButton text={auth.activation_code} label="Copiar código" />
      </div>
    </div>
  );
}

function Avatar({ role }: { role: string }) {
  const map: Record<string, [string, string, React.ReactNode]> = {
    director: ['var(--lav-bg)', 'var(--lav-fg)', <ShieldCheck key="i" size={18} />],
    docente: ['var(--mint-bg)', 'var(--mint-fg)', <GraduationCap key="i" size={18} />],
    secretaria: ['var(--amber-bg)', 'var(--amber-fg)', <UserRound key="i" size={18} />],
  };
  const [bg, fg, icon] = map[role] ?? map.docente;
  return <span className="avatar" style={{ background: bg, color: fg, borderRadius: 12 }}>{icon}</span>;
}
