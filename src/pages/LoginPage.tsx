// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from 'react';
import {
  ArrowRight,
  DatabaseBackup,
  Eye,
  EyeOff,
  GraduationCap,
  KeyRound,
  Leaf,
  LockKeyhole,
  ShieldCheck,
  WifiOff,
} from 'lucide-react';
import { useAuth } from '../context';
import { ApiError, api } from '../api';
import { Field, Modal, Msg, Spinner, ThemeSwitcher } from '../components/ui';
import { RestoreFlow } from '../components/RestoreFlow';
import { RecoveryCodesBox } from '../components/AuthorityActs';

export function LoginPage() {
  const { login, health, refreshHealth, refreshSession } = useAuth();
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [show, setShow] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [activationOpen, setActivationOpen] = useState(false);
  const [recoveryOpen, setRecoveryOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !password) {
      setError('Escribe tu usuario y contraseña.');
      return;
    }
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await login(username.trim(), password);
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.code === 'too_many_attempts') setError('Demasiados intentos fallidos. Espera 5 minutos antes de volver a intentar.');
        else if (err.code === 'locked') setError('La base de datos está bloqueada. Solo docente, subdirección o dirección pueden desbloquearla al iniciar sesión.');
        else if (err.code === 'account_disabled') setError('La cuenta está inactiva o fuera de su vigencia.');
        else if (err.code === 'unauthorized') setError('Usuario o contraseña incorrectos.');
        else setError(err.message);
      } else {
        setError('No se pudo iniciar sesión. Intenta de nuevo.');
      }
    } finally {
      setBusy(false);
    }
  };

  const finishRestore = async () => {
    setRestoreOpen(false);
    await refreshHealth();
    await refreshSession();
  };

  const canRestoreLocally = !!health?.local && !health?.needs_setup;

  return (
    <div className="auth-page">
      <aside className="auth-side">
        <div className="row">
          <div className="brand-mark"><Leaf size={21} /></div>
          <div>
            <div className="brand-name">AulaMX</div>
            <div className="brand-sub">Control escolar offline</div>
          </div>
        </div>
        <div className="auth-hero">
          <h1>Asistencia, calificaciones y acompañamiento, sin salir de la escuela.</h1>
          <p>
            Una herramienta para docentes y directivos de educación básica en México. Funciona en la red local de la escuela, sin
            conexión a internet y con la información de los alumnos protegida.
          </p>
          <div className="auth-features">
            <div className="auth-feature">
              <div className="fi"><GraduationCap size={17} /></div>
              <div><strong>Preescolar, primaria, secundaria y CAM.</strong> Campos formativos, disciplinas y evaluación cualitativa o numérica según el Plan de Estudio 2022.</div>
            </div>
            <div className="auth-feature">
              <div className="fi"><ShieldCheck size={17} /></div>
              <div><strong>Base cifrada y permisos por rol.</strong> Solo docentes y director acceden a la información académica; cada acción sensible queda registrada.</div>
            </div>
            <div className="auth-feature">
              <div className="fi"><KeyRound size={17} /></div>
              <div><strong>Llave maestra de 24 horas.</strong> Los respaldos y la extracción de la base se autorizan desde la app custodia, en otro dispositivo.</div>
            </div>
          </div>
        </div>
        <div className="auth-side-foot">
          <span className="row" style={{ gap: 6 }}><WifiOff size={14} /> Funciona sin internet</span>
          <span>·</span>
          <span>Red local con HTTPS propio</span>
        </div>
      </aside>

      <main className="auth-main">
        <div className="auth-top-tools">
          <ThemeSwitcher align="right" buttonClass="icon-btn" />
        </div>
        <div className="auth-card">
          <div className="auth-mobile-brand">
            <div className="brand-mark"><Leaf size={20} /></div>
            <div>
              <div className="brand-name" style={{ color: 'var(--text)' }}>AulaMX</div>
              <div className="brand-sub" style={{ color: 'var(--muted)' }}>Control escolar offline</div>
            </div>
          </div>
          <h2>Inicia sesión</h2>
          <p className="lead">Usa la cuenta que te entregó el director(a) del plantel o tu cuenta de autoridad ya activada. Si es tu primer ingreso, el sistema te pedirá cambiar la contraseña.</p>

          {health?.locked && (
            <div className="callout callout-warn auth-lock">
              <LockKeyhole size={18} />
              <div>
                <strong>La base de datos está bloqueada.</strong> Al iniciar sesión como docente, subdirector(a) o director(a) se
                desbloqueará automáticamente con tu contraseña, ya sea en este equipo o desde la red local. Secretaría y las cuentas
                de autoridad no pueden desbloquearla.
              </div>
            </div>
          )}

          <form className="auth-form" onSubmit={submit}>
            <div className="field">
              <label htmlFor="login-user">Usuario</label>
              <input
                id="login-user"
                className="input"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                placeholder="director, docente, autoridad…"
                disabled={busy}
                autoFocus
              />
            </div>
            <div className="field">
              <label htmlFor="login-pass">Contraseña</label>
              <div style={{ position: 'relative' }}>
                <input
                  id="login-pass"
                  className="input"
                  style={{ paddingRight: 42 }}
                  type={show ? 'text' : 'password'}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="current-password"
                  placeholder="Tu contraseña"
                  disabled={busy}
                />
                <button
                  type="button"
                  onClick={() => setShow((s) => !s)}
                  aria-label={show ? 'Ocultar contraseña' : 'Mostrar contraseña'}
                  style={{ position: 'absolute', right: 6, top: '50%', transform: 'translateY(-50%)', background: 'none', border: 0, color: 'var(--muted)', padding: 6 }}
                >
                  {show ? <EyeOff size={17} /> : <Eye size={17} />}
                </button>
              </div>
            </div>
            {error && <Msg kind="error">{error}</Msg>}
            {notice && <Msg kind="success">{notice}</Msg>}
            <button type="submit" className="btn btn-primary btn-lg btn-block" disabled={busy}>
              {busy ? <Spinner size={17} /> : <LockKeyhole size={17} />}
              {busy ? 'Verificando…' : 'Entrar a AulaMX'}
              {!busy && <ArrowRight size={17} />}
            </button>
          </form>

          <div className="mt-3" style={{ borderTop: '1px solid var(--border)', paddingTop: 14, display: 'flex', flexDirection: 'column', gap: 8 }}>
            <button type="button" className="btn btn-secondary btn-block" onClick={() => setActivationOpen(true)}>
              <KeyRound size={16} /> Activar cuenta de autoridad escolar
            </button>
            <button type="button" className="btn btn-secondary btn-block" onClick={() => setRecoveryOpen(true)}>
              <ShieldCheck size={16} /> Restablecer contraseña de autoridad
            </button>
            <div className="hint">
              Para autoridades con código de activación o código de recuperación de un solo uso. Requiere que la base ya esté desbloqueada por
              docente, subdirección o dirección. La consola de autoridad no desbloquea la base ni abre el portal académico.
            </div>
          </div>

          {canRestoreLocally && (
            <div className="mt-3" style={{ borderTop: '1px solid var(--border)', paddingTop: 14 }}>
              <button type="button" className="btn btn-secondary btn-block" onClick={() => setRestoreOpen(true)}>
                <DatabaseBackup size={16} /> Restaurar un respaldo (.aulamx)
              </button>
              <div className="hint mt-1">Disponible solo en el equipo anfitrión. Si la base está bloqueada, necesitarás la app custodia.</div>
            </div>
          )}

          <div className="auth-foot-note">
            <strong>Privacidad:</strong> la información del alumnado se guarda cifrada en este equipo. No compartas tu contraseña ni dejes la
            sesión abierta. Este programa no se conecta a internet.
          </div>
        </div>
      </main>

      <Modal open={restoreOpen} onClose={() => setRestoreOpen(false)} title="Restaurar un respaldo" subtitle="Recupera la base a partir de un archivo .aulamx" size="md" dismissible={false}>
        {restoreOpen && <RestoreFlow mode="locked" onClose={() => setRestoreOpen(false)} onApplied={finishRestore} />}
      </Modal>

      <ActivationModal
        open={activationOpen}
        onClose={() => setActivationOpen(false)}
        onActivated={(username) => {
          setActivationOpen(false);
          setUsername(username);
          setPassword('');
          setError(null);
          setNotice('Cuenta de autoridad activada. Inicia sesión con la contraseña que acabas de definir.');
        }}
      />

      <RecoveryModal
        open={recoveryOpen}
        onClose={() => setRecoveryOpen(false)}
        onRecovered={(username) => {
          setRecoveryOpen(false);
          setUsername(username);
          setPassword('');
          setError(null);
          setNotice('Contraseña de autoridad restablecida. Inicia sesión con tu nueva contraseña y guarda los códigos de recuperación nuevos.');
        }}
      />
    </div>
  );
}

function ActivationModal({
  open,
  onClose,
  onActivated,
}: {
  open: boolean;
  onClose: () => void;
  onActivated: (username: string) => void;
}) {
  const [username, setUsername] = useState('');
  const [code, setCode] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recoveryCodes, setRecoveryCodes] = useState<string[] | null>(null);
  const [activatedUsername, setActivatedUsername] = useState('');

  useEffect(() => {
    if (!open) return;
    setUsername('');
    setCode('');
    setNext('');
    setConfirm('');
    setError(null);
    setBusy(false);
    setRecoveryCodes(null);
    setActivatedUsername('');
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !code.trim()) {
      setError('Escribe tu usuario y el código de activación.');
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
    setBusy(true);
    setError(null);
    try {
      const res = await api<{ ok: boolean; user: { username: string }; recovery_codes: string[]; mensaje: string }>('/api/authority/activate', {
        method: 'POST',
        body: { username: username.trim(), code: code.trim(), new_password: next },
        silent401: true,
      });
      setActivatedUsername(res.user.username);
      setRecoveryCodes(res.recovery_codes);
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.code === 'locked') setError('La base de datos está bloqueada. Pide a un docente, subdirector(a) o director(a) que inicie sesión y vuelve a intentar la activación.');
        else setError(err.message);
      } else setError('No se pudo activar la cuenta de autoridad.');
    } finally {
      setBusy(false);
    }
  };

  if (recoveryCodes) {
    return (
      <Modal
        open={open}
        onClose={() => {}}
        title="Cuenta de autoridad activada · guarda tus códigos"
        subtitle="Los códigos de recuperación se muestran una sola vez. Sin ellos, otra autoridad deberá regenerar tu acceso."
        size="md"
        dismissible={false}
        footer={
          <button type="button" className="btn btn-primary" onClick={() => onActivated(activatedUsername)}>
            <ShieldCheck size={15} /> Ya guardé mis códigos, continuar
          </button>
        }
      >
        <div className="stack" style={{ gap: 12 }}>
          <div className="callout callout-info">
            <ShieldCheck size={18} />
            <span>La cuenta <strong>@{activatedUsername}</strong> quedó activada. Tu contraseña de autoridad no abre el portal académico ni desbloquea la base.</span>
          </div>
          <RecoveryCodesBox codes={recoveryCodes} />
        </div>
      </Modal>
    );
  }

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title="Activar cuenta de autoridad escolar"
      subtitle="El código es de un solo uso, no caduca por tiempo y se invalida al definir tu contraseña."
      size="md"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="authority-activation-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : <ShieldCheck size={15} />} Activar cuenta
          </button>
        </>
      }
    >
      <form id="authority-activation-form" className="stack" style={{ gap: 12 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        <div className="callout callout-info">
          <ShieldCheck size={18} />
          <span>Esta activación no abre el portal académico ni entrega llave de la base. Al terminar recibirás códigos de recuperación personales de un solo uso y luego iniciarás sesión en la consola de autoridad.</span>
        </div>
        <Field label="Usuario de autoridad *">
          <input className="input" value={username} onChange={(e) => setUsername(e.target.value)} autoCapitalize="none" spellCheck={false} autoComplete="username" disabled={busy} placeholder="Ej. autoridad.zona" autoFocus />
        </Field>
        <Field label="Código de activación *" hint="Empieza con AMXA1. Copia el código completo del sobre resellado.">
          <textarea
            className="textarea code-box"
            style={{ minHeight: 66, fontSize: 12.5 }}
            value={code}
            onChange={(e) => setCode(e.target.value.trim())}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            disabled={busy}
            placeholder="AMXA1.…"
          />
        </Field>
        <div className="field">
          <label>Contraseña nueva *</label>
          <input className="input" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" disabled={busy} placeholder="Mínimo 10 caracteres, con letras y números" />
        </div>
        <div className="field">
          <label>Confirmar contraseña nueva *</label>
          <input className="input" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" disabled={busy} />
        </div>
        <div className="hint">La contraseña de autoridad no caduca por tiempo; puede cambiarse voluntariamente desde la consola. Conserva los códigos de recuperación que se generarán al activar.</div>
      </form>
    </Modal>
  );
}

function RecoveryModal({
  open,
  onClose,
  onRecovered,
}: {
  open: boolean;
  onClose: () => void;
  onRecovered: (username: string) => void;
}) {
  const [username, setUsername] = useState('');
  const [code, setCode] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recoveryCodes, setRecoveryCodes] = useState<string[] | null>(null);
  const [recoveredUser, setRecoveredUser] = useState('');

  useEffect(() => {
    if (!open) return;
    setUsername('');
    setCode('');
    setNext('');
    setConfirm('');
    setError(null);
    setBusy(false);
    setRecoveryCodes(null);
    setRecoveredUser('');
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !code.trim()) {
      setError('Escribe tu usuario y un código de recuperación.');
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
    setBusy(true);
    setError(null);
    try {
      const res = await api<{ ok: boolean; user: { username: string }; recovery_codes: string[]; mensaje: string }>('/api/authority/recover', {
        method: 'POST',
        body: { username: username.trim(), recovery_code: code.trim(), new_password: next },
        silent401: true,
      });
      setRecoveredUser(res.user.username);
      setRecoveryCodes(res.recovery_codes);
    } catch (err) {
      if (err instanceof ApiError) {
        if (err.code === 'locked') setError('La base de datos está bloqueada. Pide a un docente, subdirector(a) o director(a) que inicie sesión y vuelve a intentar.');
        else setError(err.message);
      } else setError('No se pudo restablecer la contraseña de autoridad.');
    } finally {
      setBusy(false);
    }
  };

  if (recoveryCodes) {
    return (
      <Modal
        open={open}
        onClose={() => {}}
        title="Contraseña restablecida · guarda tus códigos nuevos"
        subtitle="Los códigos de recuperación anteriores quedaron invalidados. Los nuevos se muestran una sola vez."
        size="md"
        dismissible={false}
        footer={
          <button type="button" className="btn btn-primary" onClick={() => onRecovered(recoveredUser)}>
            <ShieldCheck size={15} /> Ya guardé mis códigos, continuar
          </button>
        }
      >
        <div className="stack" style={{ gap: 12 }}>
          <div className="callout callout-info">
            <ShieldCheck size={18} />
            <span>La contraseña de <strong>@{recoveredUser}</strong> quedó actualizada. Inicia sesión con tu nueva contraseña.</span>
          </div>
          <RecoveryCodesBox codes={recoveryCodes} />
        </div>
      </Modal>
    );
  }

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title="Restablecer contraseña de autoridad"
      subtitle="Usa uno de tus códigos de recuperación personales. Es de un solo uso y requiere la base desbloqueada."
      size="md"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="authority-recovery-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : <ShieldCheck size={15} />} Restablecer contraseña
          </button>
        </>
      }
    >
      <form id="authority-recovery-form" className="stack" style={{ gap: 12 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        <div className="callout callout-info">
          <ShieldCheck size={18} />
          <span>Al restablecer la contraseña se generarán códigos de recuperación nuevos y los anteriores dejarán de servir. No necesitas pedir ayuda a otra autoridad.</span>
        </div>
        <Field label="Usuario de autoridad *">
          <input className="input" value={username} onChange={(e) => setUsername(e.target.value)} autoCapitalize="none" spellCheck={false} autoComplete="username" disabled={busy} placeholder="Ej. autoridad.zona" autoFocus />
        </Field>
        <Field label="Código de recuperación *" hint="Empieza con AMXRC1. Cada código se puede usar una sola vez.">
          <textarea
            className="textarea code-box"
            style={{ minHeight: 60, fontSize: 12.5 }}
            value={code}
            onChange={(e) => setCode(e.target.value.trim())}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            disabled={busy}
            placeholder="AMXRC1.…"
          />
        </Field>
        <div className="field">
          <label>Contraseña nueva *</label>
          <input className="input" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" disabled={busy} placeholder="Mínimo 10 caracteres, con letras y números" />
        </div>
        <div className="field">
          <label>Confirmar contraseña nueva *</label>
          <input className="input" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" disabled={busy} />
        </div>
      </form>
    </Modal>
  );
}
