// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Building2,
  CalendarRange,
  CheckCircle2,
  DatabaseBackup,
  GraduationCap,
  Info,
  Save,
  ScanFace,
  ShieldCheck,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type { CustodyStatus, Period, SchoolConfig, SessionInfo } from '../types';
import { Field, LoadingBlock, Msg, PageHead, Spinner, cx } from '../components/ui';
import { evalModeLabel, tipoPlantelLabel } from '../utils';

interface ConfigPayload {
  school: SchoolConfig;
  periods: Period[];
  custodia: CustodyStatus;
  respaldo_dir: string;
  respaldo_dir_por_defecto: string;
}

type Tab = 'plantel' | 'periodos' | 'evaluacion' | 'respaldos';

export function SettingsPage() {
  const { session, setSession } = useAuth();
  const toast = useToast();
  const [tab, setTab] = useState<Tab>('plantel');
  const [data, setData] = useState<ConfigPayload | null>(null);
  const [school, setSchool] = useState<SchoolConfig | null>(null);
  const [periods, setPeriods] = useState<Period[]>([]);
  const [baseline, setBaseline] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const esAnfitrion = session!.es_anfitrion;

  const apply = useCallback((p: ConfigPayload) => {
    setData(p);
    setSchool(JSON.parse(JSON.stringify(p.school)) as SchoolConfig);
    setPeriods(JSON.parse(JSON.stringify(p.periods)) as Period[]);
    setBaseline(JSON.stringify({ school: p.school, periods: p.periods }));
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      apply(await api<ConfigPayload>('/api/config'));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, [apply]);

  useEffect(() => {
    void load();
  }, [load]);

  const dirty = useMemo(() => !!school && JSON.stringify({ school, periods }) !== baseline, [school, periods, baseline]);
  const patch = (p: Partial<SchoolConfig>) => setSchool((s) => (s ? { ...s, ...p } : s));

  const save = async () => {
    if (!school) return;
    setSaveError(null);
    if (!school.nombre.trim() || !school.cct.trim()) {
      setSaveError('El nombre del plantel y la CCT son obligatorios.');
      setTab('plantel');
      return;
    }
    if (school.fecha_inicio >= school.fecha_fin) {
      setSaveError('La fecha de inicio del ciclo debe ser anterior a la de fin.');
      setTab('periodos');
      return;
    }
    for (const p of periods) {
      if (!p.nombre.trim() || !p.inicio || !p.fin) {
        setSaveError(`Completa nombre y fechas del periodo ${p.numero}.`);
        setTab('periodos');
        return;
      }
      if (p.inicio > p.fin) {
        setSaveError(`El periodo ${p.numero} termina antes de iniciar.`);
        setTab('periodos');
        return;
      }
    }
    setSaving(true);
    try {
      const body = {
        school: {
          ...school,
          nombre: school.nombre.trim(),
          cct: school.cct.trim().toUpperCase(),
          backup_dir: school.backup_dir?.trim() ? school.backup_dir.trim() : null,
        },
        periods,
      };
      const updated = await api<SessionInfo>('/api/config', { method: 'PUT', body });
      setSession(updated);
      toast.success('Configuración guardada. Los cambios se aplican de inmediato.');
      await load();
    } catch (e) {
      setSaveError((e as Error).message);
    } finally {
      setSaving(false);
    }
  };

  if (loading || !school || !data) {
    return (
      <div className="page">
        {error ? <Msg kind="error">{error}</Msg> : <div className="card"><LoadingBlock label="Cargando configuración…" /></div>}
      </div>
    );
  }

  const tabs: { id: Tab; label: string; icon: React.ReactNode }[] = [
    { id: 'plantel', label: 'Plantel', icon: <Building2 size={16} /> },
    { id: 'periodos', label: 'Ciclo y periodos', icon: <CalendarRange size={16} /> },
    { id: 'evaluacion', label: 'Evaluación y bienestar', icon: <GraduationCap size={16} /> },
    { id: 'respaldos', label: 'Respaldos', icon: <DatabaseBackup size={16} /> },
  ];

  return (
    <div className="page">
      <PageHead
        title="Configuración del plantel"
        subtitle="Ajusta los datos institucionales, el calendario de evaluación, los umbrales de acompañamiento y los respaldos. El tipo de plantel, el tipo de CAM y el ciclo escolar quedan fijos desde la configuración inicial."
        actions={
          <>
            {dirty && <span className="badge badge-amber">Cambios sin guardar</span>}
            <button type="button" className="btn btn-primary" onClick={() => void save()} disabled={saving || !dirty}>
              {saving ? <Spinner size={15} /> : <Save size={16} />} Guardar cambios
            </button>
          </>
        }
      />

      {saveError && <div className="mb-2"><Msg kind="error">{saveError}</Msg></div>}

      <div className="settings-grid">
        <div className="settings-nav">
          {tabs.map((t) => (
            <button key={t.id} type="button" className={cx(tab === t.id && 'active')} onClick={() => setTab(t.id)}>
              {t.icon} {t.label}
            </button>
          ))}
        </div>

        <div className="stack">
          {tab === 'plantel' && (
            <div className="card card-pad">
              <div className="card-head">
                <div>
                  <div className="card-title">Datos del plantel</div>
                  <div className="card-sub">Se imprimen en boletas, reportes y credenciales de la interfaz.</div>
                </div>
                <span className={cx('badge', 'badge-green')}>{tipoPlantelLabel(school.tipo_plantel, school.cam_tipo)}</span>
              </div>
              <div className="form-grid">
                <Field label="Nombre del plantel *" className="span-2">
                  <input className="input" value={school.nombre} onChange={(e) => patch({ nombre: e.target.value })} maxLength={140} />
                </Field>
                <Field label="CCT *">
                  <input className="input" value={school.cct} onChange={(e) => patch({ cct: e.target.value.toUpperCase() })} maxLength={20} />
                </Field>
                <Field label="Turno">
                  <select className="select" value={school.turno} onChange={(e) => patch({ turno: e.target.value })}>
                    <option value="matutino">Matutino</option>
                    <option value="vespertino">Vespertino</option>
                    <option value="nocturno">Nocturno</option>
                    <option value="discontinuo">Discontinuo</option>
                    <option value="mixto">Mixto</option>
                  </select>
                </Field>
                <Field label="Entidad federativa">
                  <input className="input" value={school.entidad} onChange={(e) => patch({ entidad: e.target.value })} maxLength={80} />
                </Field>
                <Field label="Municipio o alcaldía">
                  <input className="input" value={school.municipio} onChange={(e) => patch({ municipio: e.target.value })} maxLength={100} />
                </Field>
                <Field label="Domicilio" className="span-2">
                  <input className="input" value={school.direccion} onChange={(e) => patch({ direccion: e.target.value })} maxLength={300} />
                </Field>
                <Field label="Teléfono">
                  <input className="input" value={school.telefono} onChange={(e) => patch({ telefono: e.target.value })} maxLength={40} />
                </Field>
                <Field label="Responsable o director(a)">
                  <input className="input" value={school.responsable} onChange={(e) => patch({ responsable: e.target.value })} maxLength={140} />
                </Field>
                <Field label="Modalidad">
                  <select className="select" value={school.modalidad} onChange={(e) => patch({ modalidad: e.target.value })}>
                    <option value="escolarizado">Escolarizado</option>
                    <option value="no_escolarizado">No escolarizado</option>
                    <option value="mixto">Mixto</option>
                  </select>
                </Field>
                <Field label="Tipo de plantel" hint="Definido en la configuración inicial; no puede cambiarse sin reinstalar.">
                  <input className="input" value={tipoPlantelLabel(school.tipo_plantel, school.cam_tipo)} disabled />
                </Field>
                <Field label="Ciclo escolar" hint="Los grupos, alumnos y evaluaciones pertenecen a este ciclo.">
                  <input className="input" value={school.ciclo_escolar} disabled />
                </Field>
                <Field label="Evaluación de primaria" hint="Aplica a los grupos nuevos; los existentes conservan su esquema.">
                  <input className="input" value={evalModeLabel(school.tipo_plantel === 'primaria' ? (school.primaria_eval_mode === 'asignaturas' ? 'numerico_asignaturas' : 'numerico_campos') : school.primaria_eval_mode === 'asignaturas' ? 'numerico_asignaturas' : 'numerico_campos')} disabled />
                </Field>
              </div>
            </div>
          )}

          {tab === 'periodos' && (
            <>
              <div className="card card-pad">
                <div className="card-title mb-2">Ciclo escolar</div>
                <div className="form-grid">
                  <Field label="Inicio de clases">
                    <input className="input" type="date" value={school.fecha_inicio} onChange={(e) => patch({ fecha_inicio: e.target.value })} />
                  </Field>
                  <Field label="Fin del ciclo">
                    <input className="input" type="date" value={school.fecha_fin} onChange={(e) => patch({ fecha_fin: e.target.value })} />
                  </Field>
                </div>
              </div>
              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">Periodos de evaluación</div>
                    <div className="card-sub">El Acuerdo 10/09/23 establece tres periodos. Las fechas deben estar dentro del ciclo y no traslaparse.</div>
                  </div>
                </div>
                {periods.map((p) => (
                  <div className="period-row" key={p.numero}>
                    <Field label={`Nombre del periodo ${p.numero}`}>
                      <input className="input" value={p.nombre} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, nombre: e.target.value } : x)))} maxLength={40} />
                    </Field>
                    <Field label="Inicio">
                      <input className="input" type="date" value={p.inicio} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, inicio: e.target.value } : x)))} />
                    </Field>
                    <Field label="Fin">
                      <input className="input" type="date" value={p.fin} onChange={(e) => setPeriods((xs) => xs.map((x) => (x.numero === p.numero ? { ...x, fin: e.target.value } : x)))} />
                    </Field>
                  </div>
                ))}
                <div className="callout callout-info mt-2">
                  <Info size={18} />
                  <span>Los periodos ya registrados en calificaciones se conservan por número (1, 2 y 3). Cambiar el nombre o las fechas solo modifica cómo se muestran y el rango para reportes.</span>
                </div>
              </div>
            </>
          )}

          {tab === 'evaluacion' && (
            <>
              {school.tipo_plantel === 'primaria' && (
                <div className="card card-pad">
                  <div className="card-title mb-1">Esquema de evaluación y captura en primaria</div>
                  <div className="card-sub mb-2">Define cómo capturarán los docentes en los grupos que se creen a partir de ahora. Los grupos existentes conservan su configuración.</div>
                  <div className="choice-grid">
                    <button type="button" className={cx('choice-card', school.primaria_eval_mode === 'campos' && 'selected')} onClick={() => patch({ primaria_eval_mode: 'campos' })}>
                      <strong>Por campos formativos (oficial)</strong>
                      <span>Boleta y captura con una calificación por campo. Escala 6–10 en 1.º y 5–10 en 2.º a 6.º.</span>
                    </button>
                    <button type="button" className={cx('choice-card', school.primaria_eval_mode === 'asignaturas' && 'selected')} onClick={() => patch({ primaria_eval_mode: 'asignaturas' })}>
                      <strong>Desglose por asignaturas</strong>
                      <span>Captura por asignatura; el promedio de cada campo se calcula y se usa en boletas y tablero.</span>
                    </button>
                  </div>
                </div>
              )}

              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title"><ScanFace size={17} style={{ verticalAlign: -3, marginRight: 5 }} />Reconocimiento facial</div>
                    <div className="card-sub">Apoyo opcional para el pase de lista. La asistencia manual siempre está disponible.</div>
                  </div>
                  <span className={cx('badge', school.face_enabled ? 'badge-green' : 'badge-gray')}>{school.face_enabled ? 'Activado' : 'Desactivado'}</span>
                </div>
                <label className="checkbox-row mb-2">
                  <input type="checkbox" checked={school.face_enabled} onChange={(e) => patch({ face_enabled: e.target.checked })} />
                  <span><strong>Permitir reconocimiento facial en el plantel.</strong> Solo funciona con alumnos que tengan consentimiento informado y plantilla inscrita. Si lo desactivas, se conservan las plantillas existentes pero no se podrá inscribir ni reconocer.</span>
                </label>
                <Field label={`Umbral de coincidencia: ${school.face_threshold.toFixed(2)}`} hint="Valores más altos son más estrictos (menos falsos positivos, más falsos negativos). Rango recomendado: 0.38 a 0.50. El valor de referencia de SFace es 0.363.">
                  <div className="row">
                    <input type="range" min={0.30} max={0.80} step={0.01} value={school.face_threshold} onChange={(e) => patch({ face_threshold: Number(e.target.value) })} disabled={!school.face_enabled} style={{ flex: 1, accentColor: 'var(--primary)' }} />
                    <input className="input input-sm" style={{ width: 78 }} type="number" min={0.30} max={0.80} step={0.01} value={school.face_threshold} onChange={(e) => patch({ face_threshold: Math.min(0.80, Math.max(0.30, Number(e.target.value) || 0.42)) })} disabled={!school.face_enabled} />
                  </div>
                </Field>
                <Field label={`Margen entre 1.º y 2.º alumno: ${school.face_margin.toFixed(2)}`} hint="Si dos alumnos distintos quedan más cerca que este margen, la lectura se descarta por ambigua. Recomendado: 0.06 a 0.12.">
                  <div className="row">
                    <input type="range" min={0} max={0.30} step={0.01} value={school.face_margin} onChange={(e) => patch({ face_margin: Number(e.target.value) })} disabled={!school.face_enabled} style={{ flex: 1, accentColor: 'var(--primary)' }} />
                    <input className="input input-sm" style={{ width: 78 }} type="number" min={0} max={0.30} step={0.01} value={school.face_margin} onChange={(e) => patch({ face_margin: Math.min(0.30, Math.max(0, Number(e.target.value) || 0.08)) })} disabled={!school.face_enabled} />
                  </div>
                </Field>
                <div className="callout callout-info mt-2">
                  <ShieldCheck size={18} />
                  <div>
                    <strong>Privacidad desde el diseño.</strong> Solo se guardan plantillas matemáticas de 128 dimensiones cifradas dentro de la base; no se almacenan fotografías. Al retirar el consentimiento o dar de baja al alumno, las plantillas se eliminan. El personal de secretaría no tiene acceso a esta función.
                  </div>
                </div>
              </div>

              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">Bloqueo automático de la base</div>
                    <div className="card-sub">Si nadie usa AulaMX durante este tiempo, se cierra la conexión cifrada y se piden las credenciales de nuevo. Un docente, subdirector(a) o director(a) pueden desbloquearla al iniciar sesión, desde el anfitrión o la red local.</div>
                  </div>
                  <span className={cx('badge', school.auto_lock_minutes > 0 ? 'badge-green' : 'badge-gray')}>
                    {school.auto_lock_minutes > 0 ? `${school.auto_lock_minutes} min` : 'Desactivado'}
                  </span>
                </div>
                <Field label="Minutos de inactividad (0 = desactivado)" hint="Entre 5 y 240 minutos. También puedes usar el botón «Bloquear base ahora» en cualquier momento desde el equipo anfitrión.">
                  <input
                    className="input"
                    type="number"
                    min={0}
                    max={240}
                    step={5}
                    value={school.auto_lock_minutes}
                    onChange={(e) => {
                      const raw = Math.max(0, Math.min(240, Number(e.target.value) || 0));
                      patch({ auto_lock_minutes: raw > 0 && raw < 5 ? 5 : raw });
                    }}
                  />
                </Field>
              </div>

              <div className="card card-pad">
                <div className="card-title mb-2">Umbral de alerta de asistencia</div>
                <div className="form-grid">
                  <Field label="Meta de asistencia del plantel (%)" hint="Los alumnos por debajo de este porcentaje aparecen en «A quién falta» y en las alertas del tablero.">
                    <input className="input" type="number" min={50} max={100} step={1} value={school.alerta_asistencia} onChange={(e) => patch({ alerta_asistencia: Math.min(100, Math.max(50, Number(e.target.value) || 80)) })} />
                  </Field>
                </div>
                <div className="hint mt-2">La asistencia se registra como referencia para la reflexión docente y no es criterio único de acreditación (Acuerdo 10/09/23). Este umbral es solo para el acompañamiento y las alertas del tablero.</div>
              </div>
            </>
          )}

          {tab === 'respaldos' && (
            <>
              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">Respaldos automáticos</div>
                    <div className="card-sub">AulaMX crea una copia cifrada al día mientras el servidor esté abierto y la base desbloqueada.</div>
                  </div>
                  <span className={cx('badge', school.backup_auto ? 'badge-green' : 'badge-gray')}>{school.backup_auto ? 'Activado' : 'Desactivado'}</span>
                </div>
                <label className="checkbox-row mb-2">
                  <input type="checkbox" checked={school.backup_auto} onChange={(e) => patch({ backup_auto: e.target.checked })} />
                  <span><strong>Activar respaldo automático diario.</strong> Se guarda una copia con etiqueta «automático» en la carpeta configurada.</span>
                </label>
                <div className="form-grid">
                  <Field label="Conservar los últimos N respaldos automáticos" hint="Entre 3 y 365. Los respaldos manuales y previos a restauración no se eliminan automáticamente.">
                    <input className="input" type="number" min={3} max={365} value={school.backup_keep} onChange={(e) => patch({ backup_keep: Math.min(365, Math.max(3, Number(e.target.value) || 30)) })} />
                  </Field>
                  <Field label="Carpeta de respaldos" hint={esAnfitrion ? 'Ruta local o unidad USB/NAS montada en el equipo anfitrión. Déjala vacía para usar la carpeta predeterminada.' : 'Solo el director puede cambiarla desde el equipo anfitrión. Se muestra la carpeta activa.'}>
                    <input className="input" value={school.backup_dir ?? ''} onChange={(e) => patch({ backup_dir: e.target.value || null })} placeholder={data.respaldo_dir_por_defecto} disabled={!esAnfitrion} />
                  </Field>
                </div>
                {esAnfitrion && (school.backup_dir ?? '') !== '' && (
                  <button type="button" className="btn btn-secondary btn-sm mt-2" onClick={() => patch({ backup_dir: null })}>Usar carpeta predeterminada</button>
                )}
                <div className="callout callout-warn mt-2">
                  <Info size={18} />
                  <div>
                    Carpeta activa: <code>{data.respaldo_dir}</code>. Para respaldos fuera del equipo, conecta una USB o carpeta de red local y escribe aquí su ruta (por ejemplo <code>/media/usb/AulaMX</code>). La carpeta debe existir o poder crearse y tener espacio suficiente. No uses servicios en la nube.
                  </div>
                </div>
              </div>

              <div className="card card-pad">
                <div className="card-title mb-1">Custodia de la llave maestra</div>
                <div className="card-sub mb-2">Estado actual de la custodia. La inscripción y los códigos de importación se gestionan en Respaldos.</div>
                <div className="row row-wrap">
                  <span className={cx('badge', data.custodia.configurada ? 'badge-green' : 'badge-amber')}>{data.custodia.configurada ? 'Custodia configurada' : 'Custodia pendiente'}</span>
                  {data.custodia.key_id && <span className="badge badge-gray">Huella {data.custodia.key_id}</span>}
                  <span className="badge badge-gray">Bóveda {data.custodia.vault_id}</span>
                </div>
                <div className="hint mt-2">Los respaldos cifrados se pueden crear sin la llave maestra, pero para restaurarlos en un equipo nuevo o extraer la base abierta se requiere la llave de 24 h emitida por la app custodia.</div>
              </div>
            </>
          )}

          <div className="row" style={{ justifyContent: 'flex-end' }}>
            <button type="button" className="btn btn-primary" onClick={() => void save()} disabled={saving || !dirty}>
              {saving ? <Spinner size={15} /> : <Save size={16} />} Guardar cambios
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
