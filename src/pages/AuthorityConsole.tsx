// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  CalendarClock,
  CheckCircle2,
  Eye,
  FileImage,
  FileText,
  History,
  KeyRound,
  Leaf,
  LockKeyhole,
  LogOut,
  Plus,
  Printer,
  RefreshCw,
  ShieldCheck,
  UserCog,
  UserMinus,
  UserPlus,
  UsersRound,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type {
  AuthorityAct,
  AuthorityEvidence,
  AuthorityManagementResult,
  AuthorityStaffItem,
  AuthorityStatus,
  DirectorAssignmentResult,
  Rol,
  SignRequestExecution,
  SignRequestSummary,
} from '../types';
import {
  AuthorityAccountModal,
  AuthorityResultModal,
  DirectorActModal,
  DirectorResultModal,
  MySignRequestsPanel,
  RecoveryCodesBox,
  SignRequestProgressModal,
  StaffBadge,
  type StaffOption,
} from '../components/AuthorityActs';
import {
  Avatar,
  CodeBox,
  EmptyState,
  Field,
  LoadingBlock,
  Modal,
  Msg,
  PageHead,
  Spinner,
  ThemeSwitcher,
  cx,
} from '../components/ui';
import { ACT_TIPO_LABEL, ROL_LABEL, fmtDateTime } from '../utils';

function rolLabel(rol: string): string {
  return ROL_LABEL[rol as Rol] ?? rol;
}

function actSummary(act: AuthorityAct): string {
  const r = act.result as Record<string, unknown>;
  if (typeof r.director_nombre === 'string' && r.director_nombre) {
    const user = typeof r.director_username === 'string' ? ` (@${r.director_username})` : '';
    const inh = Array.isArray(r.inhabilitados) && r.inhabilitados.length > 0
      ? ` · Inhabilita: ${r.inhabilitados.map((x) => `@${(x as { username?: string }).username ?? '?'}`).join(', ')}`
      : '';
    return `Director(a): ${r.director_nombre}${user}${inh}`;
  }
  if (typeof r.usuario === 'string') return `Cuenta: @${r.usuario}`;
  return `Cuenta: ${act.target_nombre || '—'}${act.target_username ? ` (@${act.target_username})` : ''}`;
}

export function AuthorityConsole() {
  const { session, logout, changePassword } = useAuth();
  const toast = useToast();
  const [tab, setTab] = useState<'direccion' | 'autoridades' | 'actos' | 'solicitudes'>('direccion');
  const [staff, setStaff] = useState<StaffOption[]>([]);
  const [acts, setActs] = useState<AuthorityAct[]>([]);
  const [statusInfo, setStatusInfo] = useState<AuthorityStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [directorOpen, setDirectorOpen] = useState(false);
  const [accountModal, setAccountModal] = useState<{
    action: 'crear' | 'cesar' | 'reactivar' | 'codigo';
    target: StaffOption | null;
  } | null>(null);
  const [directorResult, setDirectorResult] = useState<DirectorAssignmentResult | null>(null);
  const [authorityResult, setAuthorityResult] = useState<AuthorityManagementResult | null>(null);
  const [evidenceLoading, setEvidenceLoading] = useState<number | null>(null);
  const [evidence, setEvidence] = useState<{ act: AuthorityAct; data: AuthorityEvidence } | null>(null);
  const [constancia, setConstancia] = useState<AuthorityAct | null>(null);
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [recoveryOpen, setRecoveryOpen] = useState(false);
  const [progressRequest, setProgressRequest] = useState<SignRequestSummary | null>(null);

  const load = useCallback(async (silent = false) => {
    if (silent) setRefreshing(true);
    else setLoading(true);
    setError(null);
    try {
      const [s, a, st] = await Promise.all([
        api<AuthorityStaffItem[]>('/api/authority/staff'),
        api<AuthorityAct[]>('/api/authority/acts'),
        api<AuthorityStatus>('/api/authority/status'),
      ]);
      setStaff(
        s.map((u) => ({
          id: u.id,
          username: u.username,
          nombre: u.nombre,
          rol: u.rol,
          activo: u.activo,
          cargo: u.cargo,
          pendiente_activacion: u.pendiente_activacion,
          puede_testificar: u.puede_testificar,
        })),
      );
      setActs(a);
      setStatusInfo(st);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const me = useMemo(() => staff.find((s) => s.id === session!.user.id), [staff, session]);
  const autoridades = useMemo(() => staff.filter((s) => s.rol === 'autoridad'), [staff]);
  const activeDirector = useMemo(() => staff.find((s) => s.rol === 'director' && s.activo), [staff]);
  const activeWitnesses = statusInfo?.testigos_activos
    ?? staff.filter((s) => s.puede_testificar ?? (s.activo && ['docente', 'secretaria', 'subdirector'].includes(s.rol))).length;

  const openAccount = (action: 'crear' | 'cesar' | 'reactivar' | 'codigo', target: StaffOption | null = null) => {
    setAccountModal({ action, target });
  };

  const handleExecution = (exec: SignRequestExecution) => {
    if (exec.kind === 'director') setDirectorResult(exec.result);
    else setAuthorityResult(exec.result);
    void load(true);
  };

  const viewEvidence = async (act: AuthorityAct) => {
    setEvidenceLoading(act.id);
    try {
      const data = await api<AuthorityEvidence>(`/api/authority/acts/${act.id}/evidence`);
      setEvidence({ act, data });
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setEvidenceLoading(null);
    }
  };

  const printConstancia = () => {
    document.body.classList.add('printing-constancia');
    const cleanup = () => {
      document.body.classList.remove('printing-constancia');
      window.removeEventListener('afterprint', cleanup);
    };
    window.addEventListener('afterprint', cleanup);
    window.print();
    window.setTimeout(cleanup, 1200);
  };

  if (!session) return null;
  if (loading) {
    return (
      <div className="authority-shell">
        <div className="card"><LoadingBlock label="Abriendo consola de autoridad…" /></div>
      </div>
    );
  }

  return (
    <div className="authority-shell">
      <header className="authority-top">
        <div className="row">
          <div className="brand-mark"><Leaf size={20} /></div>
          <div>
            <div className="brand-name">AulaMX · Consola de autoridad escolar</div>
            <div className="brand-sub">{session.school.nombre} · CCT {session.school.cct} · Ciclo {session.school.ciclo_escolar}</div>
          </div>
        </div>
        <div className="row row-wrap" style={{ gap: 8 }}>
          <span className="badge badge-lav"><ShieldCheck size={12} /> Consola aislada</span>
          <ThemeSwitcher align="right" buttonClass="icon-btn" />
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => setPasswordOpen(true)}>
            <KeyRound size={14} /> Cambiar contraseña
          </button>
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => setRecoveryOpen(true)}>
            <ShieldCheck size={14} /> Recuperación
          </button>
          <button type="button" className="btn btn-secondary btn-sm" onClick={() => void logout()}>
            <LogOut size={14} /> Cerrar sesión
          </button>
        </div>
      </header>

      <main className="page" style={{ maxWidth: 1180 }}>
        <PageHead
          title="Actos de autoridad escolar"
          subtitle={
            <>
              <strong>{session.user.nombre}</strong>
              {me?.cargo ? ` · ${me.cargo}` : ''} · @{session.user.username}. Esta consola no muestra datos académicos ni
              calificaciones; cada acto exige <strong>dos testigos activos</strong> que firman con sus propias credenciales y queda auditado.
            </>
          }
          actions={
            <button type="button" className="btn btn-secondary" onClick={() => void load(true)} disabled={refreshing}>
              {refreshing ? <Spinner size={15} /> : <RefreshCw size={15} />} Actualizar
            </button>
          }
        />

        {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

        <div className="callout callout-info mb-2">
          <ShieldCheck size={18} />
          <div>
            <strong>Operación local e independiente.</strong> La dirección del plantel se resuelve aquí sin depender de un servidor
            central. Tu cuenta de autoridad no tiene llave de la base ni puede desbloquearla: si la base está bloqueada, un docente,
            subdirector(a) o director debe iniciar sesión (en el anfitrión o en la red local).
          </div>
        </div>

        <div className="row row-wrap mb-2">
          <div className="segmented soft">
            <button type="button" className={cx('seg-btn', tab === 'direccion' && 'active')} onClick={() => setTab('direccion')}>
              <UserCog size={14} style={{ verticalAlign: -2, marginRight: 5 }} /> Dirección
            </button>
            <button type="button" className={cx('seg-btn', tab === 'autoridades' && 'active')} onClick={() => setTab('autoridades')}>
              <ShieldCheck size={14} style={{ verticalAlign: -2, marginRight: 5 }} /> Autoridades ({autoridades.length})
            </button>
            <button type="button" className={cx('seg-btn', tab === 'actos' && 'active')} onClick={() => setTab('actos')}>
              <History size={14} style={{ verticalAlign: -2, marginRight: 5 }} /> Actos ({acts.length})
            </button>
            <button type="button" className={cx('seg-btn', tab === 'solicitudes' && 'active')} onClick={() => setTab('solicitudes')}>
              <RefreshCw size={14} style={{ verticalAlign: -2, marginRight: 5 }} /> Solicitudes
            </button>
          </div>
        </div>

        {tab === 'direccion' && (
          <div className="stack">
            <div className="grid grid-2">
              <div className="card card-pad">
                <div className="card-head">
                  <div>
                    <div className="card-title">Dirección vigente</div>
                    <div className="card-sub">Solo existe un director(a) activo a la vez</div>
                  </div>
                  <span className="badge badge-green"><CheckCircle2 size={12} /> Única</span>
                </div>
                {activeDirector ? (
                  <div className="row" style={{ gap: 12 }}>
                    <Avatar name={activeDirector.nombre} size="lg" />
                    <div>
                      <div style={{ fontSize: 16, fontWeight: 750 }}>{activeDirector.nombre}</div>
                      <div className="small muted">@{activeDirector.username} · {ROL_LABEL.director}</div>
                    </div>
                  </div>
                ) : (
                  <div className="callout callout-warn">
                    <AlertTriangle size={18} />
                    <span>No hay un director(a) activo. Asigna o restituye uno con dos testigos para reanudar la dirección del plantel.</span>
                  </div>
                )}
                <div className="row row-wrap mt-2">
                  <button type="button" className="btn btn-primary" onClick={() => setDirectorOpen(true)}>
                    <UserPlus size={16} /> Asignar, restituir o promover director(a)
                  </button>
                </div>
              </div>

              <div className="card card-pad">
                <div className="card-title">Requisitos del acto</div>
                <div className="card-sub" style={{ marginBottom: 10 }}>Controles aplicados por AulaMX en cada operación</div>
                <ul className="authority-rules">
                  <li><strong>Dos testigos activos</strong> distintos entre sí, de la autoridad y de la persona designada; roles docente, secretaría o subdirección.</li>
                  <li><strong>Firma desde la sesión propia</strong> de cada testigo: recibe un aviso emergente en su ventana abierta y firma con su contraseña, sin compartirla con la autoridad.</li>
                  <li><strong>Un solo director activo.</strong> Al asignar o restituir, el anterior queda inhabilitado y puede restituirse después.</li>
                  <li><strong>Evidencia opcional.</strong> Puedes adjuntar fotografía/escaneo del oficio y anotar referencia o resguardo.</li>
                  <li><strong>Historial y constancia.</strong> El acto queda en la base cifrada y puede consultarse o imprimirse desde esta consola.</li>
                </ul>
                <div className="hint mt-2">
                  Testigos activos disponibles en el directorio: <strong>{activeWitnesses}</strong>. Se necesitan al menos 2 testigos
                  con sesión abierta para firmar; para poder sustituir a cualquier cuenta testigo se recomienda un pool de 3 cuentas
                  activas entre docencia, secretaría y subdirección. Si hay menos de 2, no se podrán firmar actos hasta reactivar o crear cuentas de apoyo.
                </div>
              </div>
            </div>
            <div className="callout callout-warn">
              <AlertTriangle size={18} />
              <div>
                <strong>Entrega voluntaria.</strong> El director(a) en funciones también puede entregar la dirección desde la pantalla
                de Usuarios del portal general; esa entrega igualmente requiere dos testigos y se registra como acto de autoridad.
              </div>
            </div>
          </div>
        )}

        {tab === 'autoridades' && (
          <div className="stack">
            <div className="spread row-wrap">
              <div className="small muted">Máximo 3 cuentas de autoridad activas. Sin borrado físico: solo cese, reactivación y regeneración de código.</div>
              <button type="button" className="btn btn-primary" onClick={() => openAccount('crear')}>
                <Plus size={16} /> Nueva autoridad
              </button>
            </div>
            {autoridades.length === 0 ? (
              <div className="card"><EmptyState icon={<ShieldCheck size={26} />} title="Sin cuentas de autoridad" text="Crea la primera cuenta de autoridad con dos testigos." action={<button type="button" className="btn btn-primary" onClick={() => openAccount('crear')}><Plus size={16} /> Nueva autoridad</button>} /></div>
            ) : (
              <div className="authority-grid">
                {autoridades.map((a) => {
                  const esYo = a.id === session.user.id;
                  const activa = a.activo;
                  return (
                    <div key={a.id} className="card card-pad authority-card">
                      <div className="spread" style={{ alignItems: 'flex-start' }}>
                        <div className="row" style={{ alignItems: 'flex-start', gap: 10 }}>
                          <Avatar name={a.nombre} />
                          <div>
                            <strong>{a.nombre}</strong>
                            <div className="tiny muted">@{a.username}{esYo ? ' · tu cuenta' : ''}</div>
                            <div className="small" style={{ marginTop: 3 }}>{a.cargo || 'Autoridad escolar'}</div>
                          </div>
                        </div>
                        <div className="stack" style={{ gap: 4, alignItems: 'flex-end' }}>
                          <span className={cx('badge', activa ? 'badge-green' : 'badge-gray')}>{activa ? 'Activa' : 'Inhabilitada'}</span>
                          {activa && a.pendiente_activacion && <span className="badge badge-amber">Activación pendiente</span>}
                        </div>
                      </div>
                      <div className="row row-wrap mt-2">
                        {!activa ? (
                          <button type="button" className="btn btn-soft btn-sm" onClick={() => openAccount('reactivar', a)}>
                            <KeyRound size={14} /> Reactivar con código
                          </button>
                        ) : (
                          <>
                            <button type="button" className="btn btn-secondary btn-sm" onClick={() => openAccount('codigo', a)} disabled={esYo}>
                              <KeyRound size={14} /> Nuevo código
                            </button>
                            <button type="button" className="btn btn-danger btn-sm" onClick={() => openAccount('cesar', a)} disabled={esYo}>
                              <UserMinus size={14} /> Cesar
                            </button>
                          </>
                        )}
                      </div>
                      {esYo && <div className="hint mt-1">Tu propia cuenta no puede cesarse ni regenerar su código desde aquí; solicítalo a otra autoridad.</div>}
                    </div>
                  );
                })}
              </div>
            )}
            <div className="callout callout-info">
              <KeyRound size={18} />
              <div>
                El código de activación es de un solo uso, no caduca por tiempo y solo se guarda como hash. Las contraseñas de autoridad
                no caducan; pueden cambiarse voluntariamente o restablecerse con un nuevo código firmado por dos testigos. Debe permanecer
                al menos una autoridad activada.
              </div>
            </div>
          </div>
        )}

        {tab === 'actos' && (
          <div className="stack">
            {acts.length === 0 ? (
              <div className="card"><EmptyState icon={<History size={26} />} title="Sin actos registrados" text="Cuando se firme un acto de dirección o de cuentas de autoridad aparecerá aquí con sus testigos y evidencia." /></div>
            ) : (
              acts.map((a) => (
                <div key={a.id} className="card card-pad act-card">
                  <div className="spread row-wrap" style={{ alignItems: 'flex-start' }}>
                    <div>
                      <div className="row row-wrap" style={{ gap: 7 }}>
                        <span className="badge badge-lav"><ShieldCheck size={12} /> {ACT_TIPO_LABEL[a.tipo] ?? a.tipo}</span>
                        <span className="badge badge-gray">Acta #{a.id}</span>
                        {a.evidence_disponible && <span className="badge badge-teal"><FileImage size={12} /> Con evidencia</span>}
                      </div>
                      <div className="small" style={{ marginTop: 8 }}>
                        <strong>{actSummary(a)}</strong>
                      </div>
                      <div className="tiny muted" style={{ marginTop: 4 }}>
                        <CalendarClock size={12} style={{ verticalAlign: -2, marginRight: 4 }} />
                        {fmtDateTime(a.executed_at)} · Promovió: <strong>{a.created_by_username}</strong> ({rolLabel(a.created_by_rol)})
                      </div>
                    </div>
                    <div className="row row-wrap">
                      {a.evidence_disponible && (
                        <button type="button" className="btn btn-secondary btn-sm" onClick={() => void viewEvidence(a)} disabled={evidenceLoading === a.id}>
                          {evidenceLoading === a.id ? <Spinner size={14} /> : <Eye size={14} />} Ver evidencia
                        </button>
                      )}
                      <button type="button" className="btn btn-soft btn-sm" onClick={() => setConstancia(a)}>
                        <Printer size={14} /> Constancia
                      </button>
                    </div>
                  </div>
                  {(a.motivo || a.doc_ref || a.doc_resguardo) && (
                    <div className="act-meta">
                      {a.motivo && <div><span>Motivo</span>{a.motivo}</div>}
                      {a.doc_ref && <div><span>Referencia del oficio</span>{a.doc_ref}</div>}
                      {a.doc_resguardo && <div><span>Resguardo del original</span>{a.doc_resguardo}</div>}
                    </div>
                  )}
                  <div className="witness-read">
                    {[a.witness1, a.witness2].map((w, i) => w ? (
                      <div key={i} className="witness-read-item">
                        <CheckCircle2 size={15} />
                        <div>
                          <strong>{w.username}</strong> <span>{rolLabel(w.rol)}</span>
                          <div className="tiny muted">Firmó {fmtDateTime(w.signed_at)}</div>
                        </div>
                      </div>
                    ) : null)}
                  </div>
                </div>
              ))
            )}
          </div>
        )}

        {tab === 'solicitudes' && (
          <div className="card card-pad">
            <MySignRequestsPanel active={tab === 'solicitudes'} onExecuted={handleExecution} />
          </div>
        )}
      </main>

      <DirectorActModal
        open={directorOpen}
        mode="autoridad"
        staff={staff}
        onClose={() => setDirectorOpen(false)}
        onRequestCreated={(req) => {
          setDirectorOpen(false);
          setProgressRequest(req);
        }}
      />

      <AuthorityAccountModal
        open={!!accountModal}
        action={accountModal?.action ?? 'crear'}
        target={accountModal?.target ?? null}
        onClose={() => setAccountModal(null)}
        onRequestCreated={(req) => {
          setAccountModal(null);
          setProgressRequest(req);
        }}
      />

      <SignRequestProgressModal
        open={!!progressRequest}
        requestId={progressRequest?.id ?? null}
        onClose={() => setProgressRequest(null)}
        onExecuted={handleExecution}
      />

      <DirectorResultModal
        open={!!directorResult}
        result={directorResult}
        onClose={() => setDirectorResult(null)}
      />

      <AuthorityResultModal
        open={!!authorityResult}
        result={authorityResult}
        onClose={() => setAuthorityResult(null)}
      />

      <EvidenceModal evidence={evidence} onClose={() => setEvidence(null)} />

      <ConstanciaModal act={constancia} school={session.school} onClose={() => setConstancia(null)} onPrint={printConstancia} />

      <ChangeAuthorityPasswordModal
        open={passwordOpen}
        onClose={() => setPasswordOpen(false)}
        onChange={async (cur, next) => {
          await changePassword(cur, next);
          toast.success('Contraseña de autoridad actualizada.');
        }}
      />

      <RegenerateRecoveryCodesModal open={recoveryOpen} onClose={() => setRecoveryOpen(false)} />
    </div>
  );
}

function RegenerateRecoveryCodesModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const toast = useToast();
  const [password, setPassword] = useState('');
  const [codes, setCodes] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    setPassword('');
    setCodes(null);
    setError(null);
    setBusy(false);
  }, [open]);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!password) {
      setError('Escribe tu contraseña actual.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await api<{ ok: boolean; recovery_codes: string[] }>('/api/authority/recovery-codes', {
        method: 'POST',
        body: { password },
      });
      setCodes(res.recovery_codes);
      setPassword('');
      toast.success('Nuevos códigos de recuperación generados; los anteriores quedaron invalidados.');
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title="Códigos de recuperación de autoridad"
      subtitle="Los códigos permiten restablecer tu propia contraseña sin depender de otra autoridad."
      size="md"
      dismissible={!busy}
      footer={
        codes ? (
          <button type="button" className="btn btn-primary" onClick={onClose}>Entendido, ya los guardé</button>
        ) : (
          <>
            <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
            <button type="submit" form="recovery-regen-form" className="btn btn-primary" disabled={busy}>
              {busy ? <Spinner size={15} /> : <ShieldCheck size={15} />} Generar códigos nuevos
            </button>
          </>
        )
      }
    >
      {codes ? (
        <RecoveryCodesBox codes={codes} />
      ) : (
        <form id="recovery-regen-form" className="stack" style={{ gap: 12 }} onSubmit={submit}>
          {error && <Msg kind="error">{error}</Msg>}
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <span>Al generar códigos nuevos, todos los códigos de recuperación anteriores de tu cuenta quedarán invalidados.</span>
          </div>
          <Field label="Tu contraseña actual *">
            <input className="input" type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" disabled={busy} />
          </Field>
        </form>
      )}
    </Modal>
  );
}

function EvidenceModal({
  evidence,
  onClose,
}: {
  evidence: { act: AuthorityAct; data: AuthorityEvidence } | null;
  onClose: () => void;
}) {
  const src = evidence ? `data:${evidence.data.mime};base64,${evidence.data.base64}` : '';
  return (
    <Modal
      open={!!evidence}
      onClose={onClose}
      title={evidence ? `Evidencia del acto #${evidence.act.id}` : 'Evidencia'}
      subtitle="Fotografía o escaneo del oficio adjunto al acto. Su consulta queda registrada en la bitácora."
      size="xl"
      footer={
        <>
          {evidence && (
            <a className="btn btn-secondary" href={src} download={`evidencia-acto-${evidence.act.id}.jpg`}>
              <FileImage size={15} /> Descargar imagen
            </a>
          )}
          <button type="button" className="btn btn-primary" onClick={onClose}>Cerrar</button>
        </>
      }
    >
      {evidence && (
        <div className="stack" style={{ gap: 10 }}>
          <div className="evidence-full">
            <img src={src} alt={`Evidencia fotográfica del acto ${evidence.act.id}`} />
          </div>
          <div className="tiny muted" style={{ wordBreak: 'break-all' }}>
            {ACT_TIPO_LABEL[evidence.act.tipo] ?? evidence.act.tipo} · {fmtDateTime(evidence.act.executed_at)} · SHA-256: {evidence.data.sha256}
          </div>
        </div>
      )}
    </Modal>
  );
}

function ConstanciaModal({
  act,
  school,
  onClose,
  onPrint,
}: {
  act: AuthorityAct | null;
  school: { nombre: string; cct: string; ciclo_escolar: string; entidad: string; municipio: string };
  onClose: () => void;
  onPrint: () => void;
}) {
  if (!act) return null;
  const summary = actSummary(act);
  const r = act.result as Record<string, unknown>;
  return (
    <Modal
      open={!!act}
      onClose={onClose}
      title={`Constancia del acto #${act.id}`}
      subtitle="Documento imprimible para el expediente escolar. Usa Imprimir o Guardar como PDF."
      size="lg"
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose}>Cerrar</button>
          <button type="button" className="btn btn-primary" onClick={onPrint}><Printer size={16} /> Imprimir / Guardar PDF</button>
        </>
      }
    >
      <div className="constancia-print">
        <div className="constancia-head">
          <div className="constancia-seal"><ShieldCheck size={26} /></div>
          <div>
            <div className="constancia-kicker">AulaMX · Consola de autoridad escolar</div>
            <h2>Constancia de acto de autoridad</h2>
            <div className="constancia-school">{school.nombre} · CCT {school.cct}</div>
            <div className="constancia-school">{school.municipio}, {school.entidad} · Ciclo escolar {school.ciclo_escolar}</div>
          </div>
        </div>

        <div className="constancia-folio">
          <span>Acta número</span>
          <strong>{String(act.id).padStart(4, '0')}</strong>
          <span>Fecha y hora de ejecución</span>
          <strong>{fmtDateTime(act.executed_at)}</strong>
        </div>

        <div className="constancia-body">
          <p>
            Se hace constar que, en ejercicio de sus funciones como autoridad escolar del plantel, <strong>{act.created_by_username}</strong>{' '}
            ({rolLabel(act.created_by_rol)}) promovió el acto denominado <strong>{ACT_TIPO_LABEL[act.tipo] ?? act.tipo}</strong>, con
            fundamento en el motivo y referencia administrativa siguientes:
          </p>
          <dl className="constancia-fields">
            <dt>Acto</dt><dd>{ACT_TIPO_LABEL[act.tipo] ?? act.tipo}</dd>
            <dt>Persona o cuenta destinataria</dt><dd>{act.target_nombre || '—'}{act.target_username ? ` (@${act.target_username})` : ''}</dd>
            <dt>Resultado</dt><dd>{summary}</dd>
            <dt>Motivo o referencia</dt><dd>{act.motivo || 'No se capturó un motivo adicional.'}</dd>
            <dt>Referencia del oficio</dt><dd>{act.doc_ref || 'No registrada.'}</dd>
            <dt>Ubicación del original</dt><dd>{act.doc_resguardo || 'No registrada.'}</dd>
            {typeof r.message === 'string' && r.message && (<><dt>Detalle</dt><dd>{r.message}</dd></>)}
          </dl>

          <div className="constancia-witness-title">Firmas de testigos activos</div>
          <div className="constancia-witnesses">
            {[act.witness1, act.witness2].map((w, i) => w ? (
              <div key={i} className="constancia-witness">
                <div className="firma-line" />
                <strong>{w.username}</strong>
                <span>{rolLabel(w.rol)}</span>
                <span className="tiny">Firmó: {fmtDateTime(w.signed_at)}</span>
              </div>
            ) : null)}
          </div>

          <p className="constancia-note">
            {act.evidence_disponible
              ? `Se anexa al expediente digital la fotografía o escaneo del oficio con huella SHA-256 ${act.evidence_sha256}. La app no valida la autenticidad documental; la evidencia permanece en la base cifrada local.`
              : 'No se adjuntó evidencia fotográfica del oficio a este acto. La app no valida la autenticidad documental.'}
          </p>
          <p className="constancia-note">
            La presente constancia se emite desde la consola de autoridad escolar de AulaMX a partir del registro cifrado y auditado del
            acto. Los cambios de dirección y de cuentas de autoridad requirieron dos testigos con credenciales propias.
          </p>
          <div className="constancia-foot">
            <div>
              <div className="firma-line" />
              <span>{act.created_by_username} · Autoridad que promovió</span>
            </div>
            <div className="constancia-hash">
              Registro: acto #{act.id} · Exportado el {fmtDateTime(new Date().toISOString())}<br />
              {act.evidence_sha256 && <>SHA-256 evidencia: {act.evidence_sha256}</>}
            </div>
          </div>
        </div>
      </div>
    </Modal>
  );
}

function ChangeAuthorityPasswordModal({
  open,
  onClose,
  onChange,
}: {
  open: boolean;
  onClose: () => void;
  onChange: (current: string, next: string) => Promise<void>;
}) {
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setCurrent('');
    setNext('');
    setConfirm('');
    setError(null);
    setBusy(false);
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!current) {
      setError('Escribe tu contraseña actual.');
      return;
    }
    if (next.length < 10 || !/[A-Za-zÁÉÍÓÚáéíóúÑñ]/.test(next) || !/\d/.test(next)) {
      setError('La contraseña nueva debe tener al menos 10 caracteres, con letras y números.');
      return;
    }
    if (next !== confirm) {
      setError('La confirmación no coincide con la contraseña nueva.');
      return;
    }
    if (next === current) {
      setError('La contraseña nueva debe ser diferente de la actual.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await onChange(current, next);
      onClose();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title="Cambiar contraseña de autoridad"
      subtitle="Tu contraseña no caduca por tiempo. Puedes cambiarla voluntariamente cuando lo necesites."
      size="md"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="authority-pass-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : <LockKeyhole size={15} />} Guardar contraseña
          </button>
        </>
      }
    >
      <form id="authority-pass-form" className="stack" style={{ gap: 12 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        <Field label="Contraseña actual *">
          <input className="input" type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="current-password" disabled={busy} />
        </Field>
        <Field label="Contraseña nueva *" hint="Mínimo 10 caracteres, con letras y números.">
          <input className="input" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" disabled={busy} />
        </Field>
        <Field label="Confirmar contraseña nueva *">
          <input className="input" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" disabled={busy} />
        </Field>
        <div className="callout callout-info">
          <ShieldCheck size={18} />
          <span>Tu cuenta de autoridad no guarda llave de la base ni acceso a datos académicos; se protege con contraseña, bloqueo por intentos fallidos, sesión con expiración y actos firmados por dos testigos.</span>
        </div>
      </form>
    </Modal>
  );
}
