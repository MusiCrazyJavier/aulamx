// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  History,
  KeyRound,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  ShieldAlert,
  ShieldCheck,
  UserCog,
  UserPlus,
  UsersRound,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type {
  AuditRow,
  AuthorityManagementResult,
  AuthorityStatus,
  DirectorAssignmentResult,
  Rol,
  SignRequestExecution,
  SignRequestSummary,
  UserInfo,
} from '../types';
import { CodeBox, ConfirmModal, EmptyState, Field, LoadingBlock, Modal, Msg, PageHead, Spinner, cx } from '../components/ui';
import {
  AuthorityResultModal,
  DirectorActModal,
  DirectorResultModal,
  MySignRequestsPanel,
  RescueActModal,
  SignRequestProgressModal,
  type StaffOption,
} from '../components/AuthorityActs';
import { ROL_LABEL, accionLabel, fmtDate, fmtDateTime, isoToInput } from '../utils';

const ROL_BADGE: Record<Rol, string> = {
  director: 'badge-lav',
  subdirector: 'badge-blue',
  docente: 'badge-green',
  secretaria: 'badge-amber',
  autoridad: 'badge-lav',
};

export function UsersPage() {
  const { session, logout } = useAuth();
  const toast = useToast();
  const [tab, setTab] = useState<'usuarios' | 'auditoria'>('usuarios');
  const [users, setUsers] = useState<UserInfo[]>([]);
  const [audit, setAudit] = useState<AuditRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<UserInfo | null>(null);
  const [credential, setCredential] = useState<{ username: string; nombre: string; password: string; title: string } | null>(null);
  const [resetTarget, setResetTarget] = useState<UserInfo | null>(null);
  const [resetBusy, setResetBusy] = useState(false);
  const [auditQuery, setAuditQuery] = useState('');
  const [auditLoading, setAuditLoading] = useState(false);
  const [authorityStatus, setAuthorityStatus] = useState<AuthorityStatus | null>(null);
  const [handoverOpen, setHandoverOpen] = useState(false);
  const [handoverResult, setHandoverResult] = useState<DirectorAssignmentResult | null>(null);
  const [rescueOpen, setRescueOpen] = useState(false);
  const [requestsOpen, setRequestsOpen] = useState(false);
  const [progressRequest, setProgressRequest] = useState<SignRequestSummary | null>(null);
  const [authorityResult, setAuthorityResult] = useState<AuthorityManagementResult | null>(null);

  const loadUsers = useCallback(async () => {
    setError(null);
    try {
      setUsers(await api<UserInfo[]>('/api/users'));
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  const loadAuthorityStatus = useCallback(async () => {
    try {
      setAuthorityStatus(await api<AuthorityStatus>('/api/authority/status'));
    } catch {
      setAuthorityStatus(null);
    }
  }, []);

  const loadAudit = useCallback(async () => {
    setAuditLoading(true);
    try {
      setAudit(await api<AuditRow[]>('/api/audit?limit=200'));
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setAuditLoading(false);
    }
  }, [toast]);

  useEffect(() => {
    void loadUsers();
    void loadAudit();
    void loadAuthorityStatus();
  }, [loadUsers, loadAudit, loadAuthorityStatus]);

  const staffOptions: StaffOption[] = useMemo(
    () =>
      users.map((u) => ({
        id: u.id,
        username: u.username,
        nombre: u.nombre,
        rol: u.rol,
        activo: u.activo,
        must_change_password: u.must_change_password,
        puede_testificar: u.activo && !u.must_change_password && ['docente', 'secretaria', 'subdirector'].includes(u.rol),
      })),
    [users],
  );

  const handleExecution = (exec: SignRequestExecution) => {
    if (exec.kind === 'director') {
      setHandoverResult(exec.result);
    } else {
      setAuthorityResult(exec.result);
    }
    void loadUsers();
    void loadAuthorityStatus();
    void loadAudit();
  };

  const filteredAudit = useMemo(() => {
    const q = auditQuery.trim().toLowerCase();
    if (!q) return audit;
    return audit.filter((a) => [a.username, a.rol, a.accion, a.entidad ?? '', a.detalle, accionLabel(a.accion)].some((v) => v.toLowerCase().includes(q)));
  }, [audit, auditQuery]);

  const doReset = async () => {
    if (!resetTarget) return;
    setResetBusy(true);
    try {
      const r = await api<{ temporary_password: string; mensaje: string }>(`/api/users/${resetTarget.id}/reset-password`, { method: 'POST', body: {} });
      setCredential({ username: resetTarget.username, nombre: resetTarget.nombre, password: r.temporary_password, title: 'Contraseña restablecida' });
      setResetTarget(null);
      void loadUsers();
      void loadAudit();
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setResetBusy(false);
    }
  };

  if (loading) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando usuarios…" /></div></div>;
  }

  return (
    <div className="page">
      <PageHead
        title="Usuarios y permisos"
        subtitle="Cuentas del personal del plantel. Los roles separan lo que cada persona puede ver y hacer; las acciones sensibles quedan en la bitácora de auditoría."
        actions={
          tab === 'usuarios' ? (
            <>
              <button type="button" className="btn btn-secondary" onClick={() => setRequestsOpen(true)}>
                <History size={16} /> Solicitudes de acto
              </button>
              <button type="button" className="btn btn-secondary" onClick={() => setHandoverOpen(true)}>
                <UserCog size={16} /> Entregar dirección
              </button>
              <button type="button" className="btn btn-primary" onClick={() => { setEditing(null); setFormOpen(true); }}>
                <UserPlus size={16} /> Nuevo usuario
              </button>
            </>
          ) : (
            <button type="button" className="btn btn-secondary" onClick={() => void loadAudit()} disabled={auditLoading}>
              {auditLoading ? <Spinner size={15} /> : <RefreshCw size={15} />} Actualizar bitácora
            </button>
          )
        }
      />

      <div className="row row-wrap mb-2">
        <div className="segmented soft">
          <button type="button" className={cx('seg-btn', tab === 'usuarios' && 'active')} onClick={() => setTab('usuarios')}><UserCog size={14} style={{ verticalAlign: -2, marginRight: 5 }} />Usuarios ({users.length})</button>
          <button type="button" className={cx('seg-btn', tab === 'auditoria' && 'active')} onClick={() => setTab('auditoria')}><History size={14} style={{ verticalAlign: -2, marginRight: 5 }} />Bitácora de auditoría</button>
        </div>
      </div>

      {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

      {tab === 'usuarios' && (
        <>
          {(authorityStatus?.puede_bootstrap || authorityStatus?.puede_rescatar) && (
            <div className="callout callout-warn mb-2">
              <ShieldAlert size={18} />
              <div style={{ flex: 1 }}>
                {authorityStatus.total === 0 ? (
                  <>
                    <strong>Esta instalación aún no tiene cuentas de autoridad escolar.</strong> Registra la primera cuenta desde el
                    equipo anfitrión. El acto requiere dos testigos activos que firmarán desde su propia sesión; después las autoridades
                    se gestionan en su consola aislada.
                  </>
                ) : (
                  <>
                    <strong>Rescate local de autoridades (emergencia).</strong> Hay {authorityStatus.activadas} autoridad(es)
                    activada(s) y {authorityStatus.pendientes_activacion} pendiente(s). Si se perdieron los códigos de activación o la
                    única autoridad activada no puede iniciar sesión, puedes solicitar un rescate desde el anfitrión con dos testigos
                    activos. Con dos o más autoridades activadas este rescate se bloquea y debe intervenir otra autoridad.
                  </>
                )}
                <div className="row row-wrap mt-2">
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={() => setRescueOpen(true)}
                    disabled={!session!.es_anfitrion}
                  >
                    <ShieldCheck size={14} /> {authorityStatus.total === 0 ? 'Registrar primera autoridad' : 'Abrir rescate de autoridades'}
                  </button>
                  {!session!.es_anfitrion && <span className="tiny muted">Disponible solo en el equipo anfitrión.</span>}
                </div>
              </div>
            </div>
          )}

          {authorityStatus && authorityStatus.total > 0 && (
            <div className={cx('callout mb-2', authorityStatus.testigos_activos >= 3 ? 'callout-info' : 'callout-warn')}>
              <UsersRound size={18} />
              <div style={{ flex: 1 }}>
                <strong>Preparación de testigos para actos de autoridad.</strong> Cuentas activas con contraseña ya cambiada entre
                docencia, secretaría y subdirección: <strong>{authorityStatus.testigos_activos}</strong> (recomendado: 3). Con 2 testigos
                puedes crear un director externo, pero para promover o sustituir a una cuenta testigo necesitas dos testigos distintos
                de ella; por eso el pool recomendado es de 3 cuentas activas. Activa secretaría o crea otro docente/subdirector(a) si
                necesitas más disponibles. Los testigos deben tener su sesión abierta para recibir el aviso de firma.
              </div>
            </div>
          )}

          <div className="callout callout-info mb-2">
            <ShieldCheck size={18} />
            <div>
              <strong>Matriz de permisos.</strong> <strong>Director(a):</strong> administra el plantel, usuarios, bajas lógicas y respaldos;
              es el único titular de la dirección y puede entregarla voluntariamente con dos testigos.
              <strong> Subdirector(a):</strong> apoyo académico, testigo de actos y desbloqueo de la base; sin administración de
              usuarios, respaldos, configuración, cierre de ciclo ni exportación.
              <strong> Docente:</strong> gestiona alumnos de sus grupos, asistencia, calificaciones, reconocimiento facial y reportes de sus grupos.
              <strong> Secretaría:</strong> solo consulta, inscribe alumnos y genera reportes de asistencia; su cuenta se activa con vigencia y sin acceso a calificaciones ni biometría.
              <strong> Autoridad escolar:</strong> se crea en el levantamiento inicial o en su consola aislada; no aparece en esta lista ni tiene acceso académico.
            </div>
          </div>
          <div className="table-wrap">
            <table className="table" style={{ minWidth: 860 }}>
              <thead>
                <tr>
                  <th>Usuario</th>
                  <th>Rol</th>
                  <th>Estado</th>
                  <th>Vigencia</th>
                  <th>Último ingreso</th>
                  <th className="right">Acciones</th>
                </tr>
              </thead>
              <tbody>
                {users.map((u) => {
                  const esUnoMismo = u.id === session!.user.id;
                  const directorProtegido = u.rol === 'director' && !esUnoMismo;
                  return (
                    <tr key={u.id}>
                      <td>
                        <strong>{u.nombre}</strong>
                        <div className="tiny muted">@{u.username}{esUnoMismo ? ' · tu cuenta' : ''}</div>
                      </td>
                      <td><span className={cx('badge', ROL_BADGE[u.rol])}>{ROL_LABEL[u.rol]}</span></td>
                      <td>
                        <span className={cx('badge', u.activo ? 'badge-green' : 'badge-gray')}>{u.activo ? 'Activa' : 'Inactiva'}</span>
                        {u.must_change_password && <div className="tiny muted" style={{ marginTop: 3 }}>Debe cambiar contraseña</div>}
                      </td>
                      <td className="small">
                        {u.rol === 'secretaria' ? (
                          u.valid_from || u.valid_until ? <>{u.valid_from ? fmtDate(u.valid_from) : 'Sin inicio'} → {u.valid_until ? fmtDate(u.valid_until) : 'sin límite'}</> : <span className="muted">Sin vigencia definida</span>
                        ) : <span className="muted">Permanente</span>}
                      </td>
                      <td className="small">{u.last_login ? fmtDateTime(u.last_login) : <span className="muted">Nunca</span>}</td>
                      <td className="right">
                        {directorProtegido ? (
                          <span className="tiny muted">Titular anterior · solo autoridad escolar puede restituirla o reemplazarla</span>
                        ) : (
                          <div className="row" style={{ justifyContent: 'flex-end', gap: 6 }}>
                            <button type="button" className="btn btn-secondary btn-sm" onClick={() => { setEditing(u); setFormOpen(true); }}><Pencil size={14} /> Editar</button>
                            <button type="button" className="btn btn-soft btn-sm" onClick={() => setResetTarget(u)}><KeyRound size={14} /> Restablecer</button>
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <div className="hint mt-1">Las cuentas nuevas reciben una contraseña temporal aleatoria que se muestra una sola vez; el usuario deberá cambiarla en su primer ingreso. Restablecer una contraseña cierra las sesiones abiertas de esa cuenta. Solo puede existir un subdirector(a) activo y un director(a) activo; la dirección no se crea ni se promueve desde este formulario.</div>
        </>
      )}

      {tab === 'auditoria' && (
        <>
          <div className="toolbar mb-2">
            <Field label="Filtrar bitácora" className="grow">
              <div style={{ position: 'relative' }}>
                <Search size={16} style={{ position: 'absolute', left: 11, top: '50%', transform: 'translateY(-50%)', color: 'var(--muted)' }} />
                <input className="input" style={{ paddingLeft: 34 }} placeholder="Usuario, acción, detalle…" value={auditQuery} onChange={(e) => setAuditQuery(e.target.value)} />
              </div>
            </Field>
            <span className="badge badge-gray" style={{ marginBottom: 6 }}>{filteredAudit.length} registro(s)</span>
          </div>
          {auditLoading && audit.length === 0 ? (
            <div className="card"><LoadingBlock label="Cargando bitácora…" /></div>
          ) : filteredAudit.length === 0 ? (
            <div className="card"><EmptyState icon={<History size={26} />} title="Sin registros" text="No hay eventos que coincidan con el filtro." /></div>
          ) : (
            <div className="table-wrap" style={{ maxHeight: 620, overflowY: 'auto' }}>
              <table className="table compact" style={{ minWidth: 780 }}>
                <thead><tr><th>Fecha y hora</th><th>Usuario</th><th>Acción</th><th>Detalle</th></tr></thead>
                <tbody>
                  {filteredAudit.map((a) => (
                    <tr key={a.id}>
                      <td style={{ whiteSpace: 'nowrap' }}>{fmtDateTime(a.ts)}</td>
                      <td><strong>{a.username}</strong><div className="tiny muted">{a.rol}</div></td>
                      <td><span className="badge badge-gray">{accionLabel(a.accion)}</span></td>
                      <td className="small muted">{a.detalle || '—'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          <div className="hint mt-1">La bitácora registra inicios de sesión, cambios de contraseña, altas y bajas, inscripción de rostros, reportes, respaldos, restauraciones y exportaciones. Solo el director puede consultarla.</div>
        </>
      )}

      <UserFormModal
        open={formOpen}
        initial={editing}
        selfId={session!.user.id}
        onClose={() => setFormOpen(false)}
        onCreated={(cred) => {
          setFormOpen(false);
          setCredential(cred);
          void loadUsers();
          void loadAudit();
        }}
        onSaved={() => {
          setFormOpen(false);
          void loadUsers();
          void loadAudit();
        }}
      />

      <Modal
        open={!!credential}
        onClose={() => setCredential(null)}
        title={credential?.title ?? 'Contraseña temporal'}
        subtitle="Muéstrala o entrégala directamente a la persona responsable. No se volverá a mostrar."
        size="sm"
        footer={<button type="button" className="btn btn-primary" onClick={() => setCredential(null)}>Entendido, ya la guardé</button>}
      >
        {credential && (
          <div className="stack" style={{ gap: 12 }}>
            <div className="callout callout-warn">
              <KeyRound size={18} />
              <div>
                <strong>{credential.nombre}</strong> (@{credential.username}) deberá cambiar esta contraseña en su primer inicio de sesión.
              </div>
            </div>
            <div>
              <div className="field-label mb-2">Contraseña temporal</div>
              <CodeBox text={credential.password} />
            </div>
          </div>
        )}
      </Modal>

      <ConfirmModal
        open={!!resetTarget}
        title="Restablecer contraseña"
        confirmLabel="Generar contraseña temporal"
        busy={resetBusy}
        onClose={() => { if (!resetBusy) setResetTarget(null); }}
        onConfirm={() => void doReset()}
      >
        <p>Se generará una nueva contraseña temporal para <strong>{resetTarget?.nombre}</strong> (@{resetTarget?.username}) y se cerrarán sus sesiones abiertas. La contraseña anterior dejará de funcionar.</p>
        <p className="small muted">La nueva contraseña se mostrará una sola vez y deberá cambiarse en el siguiente inicio de sesión.</p>
      </ConfirmModal>

      <DirectorActModal
        open={handoverOpen}
        mode="director"
        staff={staffOptions}
        onClose={() => setHandoverOpen(false)}
        onRequestCreated={(req) => {
          setHandoverOpen(false);
          setProgressRequest(req);
        }}
      />

      <RescueActModal
        open={rescueOpen}
        onClose={() => setRescueOpen(false)}
        onRequestCreated={(req) => {
          setRescueOpen(false);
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
        open={!!handoverResult}
        result={handoverResult}
        closeLabel="Entendido, cerrar sesión de dirección"
        onClose={() => {
          setHandoverResult(null);
          void logout();
        }}
      />

      <AuthorityResultModal
        open={!!authorityResult}
        result={authorityResult}
        onClose={() => setAuthorityResult(null)}
      />

      <Modal
        open={requestsOpen}
        onClose={() => setRequestsOpen(false)}
        title="Solicitudes de acto"
        subtitle="Solicitudes creadas por la dirección: entrega voluntaria y rescate local de autoridades. Las firmas se recogen en la sesión de cada testigo."
        size="lg"
        footer={<button type="button" className="btn btn-primary" onClick={() => setRequestsOpen(false)}>Cerrar</button>}
      >
        {requestsOpen && <MySignRequestsPanel active={requestsOpen} onExecuted={handleExecution} />}
      </Modal>
    </div>
  );
}

function UserFormModal({
  open,
  initial,
  selfId,
  onClose,
  onCreated,
  onSaved,
}: {
  open: boolean;
  initial: UserInfo | null;
  selfId: number;
  onClose: () => void;
  onCreated: (c: { username: string; nombre: string; password: string; title: string }) => void;
  onSaved: () => void;
}) {
  const toast = useToast();
  const [username, setUsername] = useState('');
  const [nombre, setNombre] = useState('');
  const [rol, setRol] = useState<Rol>('docente');
  const [activo, setActivo] = useState(true);
  const [validFrom, setValidFrom] = useState('');
  const [validUntil, setValidUntil] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const esUnoMismo = !!initial && initial.id === selfId;

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (initial) {
      setUsername(initial.username);
      setNombre(initial.nombre);
      setRol(initial.rol);
      setActivo(initial.activo);
      setValidFrom(isoToInput(initial.valid_from));
      setValidUntil(isoToInput(initial.valid_until));
    } else {
      setUsername('');
      setNombre('');
      setRol('docente');
      setActivo(true);
      setValidFrom('');
      setValidUntil('');
    }
  }, [open, initial]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!nombre.trim()) {
      setError('El nombre es obligatorio.');
      return;
    }
    if (!initial && !/^[a-z0-9._-]{3,32}$/.test(username.trim().toLowerCase())) {
      setError('El usuario debe tener de 3 a 32 caracteres: letras minúsculas, números, punto, guion o guion bajo.');
      return;
    }
    if (rol === 'secretaria' && validFrom && validUntil && validFrom > validUntil) {
      setError('La vigencia de la cuenta termina antes de iniciar.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      if (initial) {
        await api(`/api/users/${initial.id}`, {
          method: 'PUT',
          body: {
            nombre: nombre.trim(),
            rol,
            activo,
            valid_from: rol === 'secretaria' && validFrom ? validFrom : null,
            valid_until: rol === 'secretaria' && validUntil ? validUntil : null,
          },
        });
        toast.success('Usuario actualizado.');
        onSaved();
      } else {
        const r = await api<{ user: UserInfo; temporary_password: string }>('/api/users', {
          method: 'POST',
          body: {
            username: username.trim().toLowerCase(),
            nombre: nombre.trim(),
            rol,
            valid_from: rol === 'secretaria' && validFrom ? validFrom : null,
            valid_until: rol === 'secretaria' && validUntil ? validUntil : null,
          },
        });
        onCreated({ username: r.user.username, nombre: r.user.nombre, password: r.temporary_password, title: 'Cuenta creada' });
      }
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
      title={initial ? `Editar usuario · @${initial.username}` : 'Nuevo usuario'}
      subtitle={initial ? 'Cambios de rol o desactivación cierran las sesiones abiertas de la cuenta' : 'Se generará una contraseña temporal aleatoria de un solo uso'}
      size="md"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="user-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : initial ? <Pencil size={15} /> : <Plus size={16} />}
            {initial ? 'Guardar cambios' : 'Crear usuario'}
          </button>
        </>
      }
    >
      <form id="user-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        {esUnoMismo && <div className="callout callout-info"><ShieldCheck size={18} /><span>No puedes quitarte tu propio rol de director ni desactivar tu cuenta. Para cambiar tu nombre o contraseña usa esta pantalla o el cambio de contraseña.</span></div>}
        <div className="form-grid">
          <Field label="Nombre completo *">
            <input className="input" value={nombre} onChange={(e) => setNombre(e.target.value)} maxLength={120} placeholder="Nombre y apellidos" autoFocus />
          </Field>
          <Field label="Usuario *" hint={initial ? 'El nombre de usuario no se puede cambiar.' : 'Solo minúsculas, números, punto, guion o guion bajo.'}>
            <input className="input" value={username} onChange={(e) => setUsername(e.target.value.toLowerCase().replace(/\s/g, ''))} maxLength={32} disabled={!!initial || busy} placeholder="Ej. maestra.ana" autoCapitalize="none" spellCheck={false} />
          </Field>
          <Field
            label="Rol *"
            hint={
              rol === 'director'
                ? 'Administra el plantel, usuarios, bajas y respaldos; único titular de la dirección.'
                : rol === 'subdirector'
                  ? 'Apoyo académico, testigo de actos y desbloqueo de la base; sin administración de usuarios, respaldos, configuración, cierre ni exportación.'
                  : rol === 'docente'
                    ? 'Gestiona sus grupos, alumnos, asistencia, calificaciones y reportes.'
                    : 'Acceso limitado, con vigencia: consulta, inscribe alumnos y reportes de asistencia; no desbloquea la base.'
            }
          >
            <select className="select" value={rol} onChange={(e) => setRol(e.target.value as Rol)} disabled={esUnoMismo}>
              {initial?.rol === 'director' && <option value="director">Director(a) — administrador único</option>}
              <option value="subdirector">Subdirector(a) — apoyo académico y testigo</option>
              <option value="docente">Docente</option>
              <option value="secretaria">Secretaría — acceso limitado</option>
            </select>
          </Field>
          {initial && (
            <Field label="Estado de la cuenta">
              <label className="checkbox-row" style={{ marginTop: 8 }}>
                <input type="checkbox" checked={activo} onChange={(e) => setActivo(e.target.checked)} disabled={esUnoMismo} />
                <span>Cuenta activa (puede iniciar sesión)</span>
              </label>
            </Field>
          )}
        </div>
        {rol === 'secretaria' && (
          <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
            <div className="small strong" style={{ marginBottom: 8 }}>Vigencia del acceso de secretaría</div>
            <div className="form-grid">
              <Field label="Válida desde" hint="Opcional. Si se deja vacío, rige desde su activación.">
                <input className="input" type="date" value={validFrom} onChange={(e) => setValidFrom(e.target.value)} />
              </Field>
              <Field label="Válida hasta" hint="Opcional. El acceso se bloquea automáticamente al terminar esta fecha.">
                <input className="input" type="date" value={validUntil} onChange={(e) => setValidUntil(e.target.value)} />
              </Field>
            </div>
            <div className="hint mt-1">La cuenta de secretaría no puede desbloquear la base ni acceder a calificaciones, reconocimiento facial, respaldos o configuración. El director puede desactivarla en cualquier momento.</div>
          </div>
        )}
      </form>
    </Modal>
  );
}
