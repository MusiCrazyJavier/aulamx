// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from 'react';
import { ArrowRight, Leaf, LockKeyhole, LogOut, ShieldCheck } from 'lucide-react';
import { useAuth } from '../context';
import { Msg, Spinner } from '../components/ui';
import { ApiError } from '../api';

export function ForcePasswordChange() {
  const { session, changePassword, logout } = useAuth();
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!session) return null;

  const policy = (p: string) => {
    if (p.length < 10) return 'Debe tener al menos 10 caracteres.';
    if (!/[A-Za-zÁÉÍÓÚáéíóúÑñ]/.test(p) || !/\d/.test(p)) return 'Debe incluir al menos una letra y un número.';
    return null;
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!current) {
      setError('Escribe tu contraseña temporal actual.');
      return;
    }
    const pe = policy(next);
    if (pe) {
      setError(pe);
      return;
    }
    if (next !== confirm) {
      setError('La confirmación no coincide con la contraseña nueva.');
      return;
    }
    if (next === current) {
      setError('La contraseña nueva debe ser diferente de la temporal.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await changePassword(current, next);
    } catch (err) {
      setError(err instanceof ApiError ? err.message : 'No se pudo cambiar la contraseña.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="auth-page" style={{ gridTemplateColumns: '1fr' }}>
      <main className="auth-main" style={{ background: 'var(--content-bg)' }}>
        <div className="auth-card">
          <div className="row" style={{ marginBottom: 22 }}>
            <div className="brand-mark"><Leaf size={20} /></div>
            <div>
              <div className="brand-name" style={{ color: 'var(--text)' }}>AulaMX</div>
              <div className="brand-sub" style={{ color: 'var(--muted)' }}>{session.school.nombre}</div>
            </div>
          </div>
          <div className="report-icon" style={{ background: 'var(--amber-bg)', color: 'var(--amber-fg)', width: 46, height: 46, marginBottom: 12 }}>
            <LockKeyhole size={22} />
          </div>
          <h2>Cambia tu contraseña inicial</h2>
          <p className="lead">
            Hola, <strong>{session.user.nombre}</strong>. Por seguridad, debes reemplazar la contraseña temporal antes de continuar.
            {session.user.rol === 'autoridad'
              ? ' Esta contraseña protege tu consola de autoridad; tu cuenta no desbloquea la base ni accede al portal académico.'
              : ' Esta contraseña también protege tu acceso a la base cifrada.'}
          </p>
          <form className="auth-form" onSubmit={submit}>
            <div className="field">
              <label>Contraseña temporal actual</label>
              <input className="input" type="password" value={current} onChange={(e) => setCurrent(e.target.value)} autoComplete="current-password" disabled={busy} autoFocus />
            </div>
            <div className="field">
              <label>Contraseña nueva</label>
              <input className="input" type="password" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" disabled={busy} placeholder="Mínimo 10 caracteres, con letras y números" />
              {next && policy(next) && <span className="hint" style={{ color: 'var(--red-fg)' }}>{policy(next)}</span>}
            </div>
            <div className="field">
              <label>Confirmar contraseña nueva</label>
              <input className="input" type="password" value={confirm} onChange={(e) => setConfirm(e.target.value)} autoComplete="new-password" disabled={busy} />
            </div>
            {error && <Msg kind="error">{error}</Msg>}
            <div className="callout callout-info">
              <ShieldCheck size={18} />
              <span>
                {session.user.rol === 'autoridad'
                  ? 'No uses contraseñas compartidas ni datos evidentes. Otra autoridad puede generar un nuevo código de activación con dos testigos si olvidas tu contraseña.'
                  : 'No uses contraseñas compartidas ni datos evidentes. El director puede restablecer tu contraseña si la olvidas.'}
              </span>
            </div>
            <button type="submit" className="btn btn-primary btn-lg btn-block" disabled={busy}>
              {busy ? <Spinner size={17} /> : <ShieldCheck size={17} />} Guardar contraseña y continuar {!busy && <ArrowRight size={17} />}
            </button>
            <button type="button" className="btn btn-ghost btn-block" onClick={() => void logout()} disabled={busy}>
              <LogOut size={15} /> Cerrar sesión
            </button>
          </form>
        </div>
      </main>
    </div>
  );
}
