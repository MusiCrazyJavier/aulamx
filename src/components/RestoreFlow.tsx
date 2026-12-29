// SPDX-License-Identifier: GPL-3.0-or-later
import { useRef, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  CheckCircle2,
  DatabaseBackup,
  FileUp,
  KeyRound,
  Loader2,
  ShieldCheck,
  Upload,
} from 'lucide-react';
import { api, apiUploadBackup } from '../api';
import type { MasterChallengeResponse, RestoreApplyResponse, RestoreInspectResponse, RestoreSummary } from '../types';
import { CodeBox, CopyButton, Msg } from './ui';

type Step = 'select' | 'inspect' | 'challenge' | 'respond' | 'validated' | 'applied';

export function RestoreFlow({
  mode,
  onApplied,
  onClose,
}: {
  mode: 'locked' | 'online';
  onApplied: () => void;
  onClose: () => void;
}) {
  const [step, setStep] = useState<Step>('select');
  const [file, setFile] = useState<File | null>(null);
  const [inspect, setInspect] = useState<RestoreInspectResponse | null>(null);
  const [recoveryPin, setRecoveryPin] = useState('');
  const [challenge, setChallenge] = useState<MasterChallengeResponse | null>(null);
  const [responseCode, setResponseCode] = useState('');
  const [summary, setSummary] = useState<RestoreSummary | null>(null);
  const [applied, setApplied] = useState<RestoreApplyResponse | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const pendingId = inspect?.pending_id ?? '';

  const upload = async (f: File) => {
    setBusy(true);
    setError(null);
    try {
      const r = await apiUploadBackup('/api/recovery/upload', f);
      setInspect(r);
      setStep('inspect');
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const askChallenge = async () => {
    if (recoveryPin.trim().length < 10) {
      setError('La clave de autorización de recuperación debe tener al menos 10 caracteres.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const r = await api<MasterChallengeResponse>('/api/recovery/challenge', {
        method: 'POST',
        body: { pending_id: pendingId, recovery_pin: recoveryPin },
      });
      setChallenge(r);
      setResponseCode('');
      setStep('challenge');
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const sendResponse = async (code: string) => {
    setBusy(true);
    setError(null);
    try {
      const r = await api<RestoreSummary>('/api/recovery/respond', {
        method: 'POST',
        body: { pending_id: pendingId, response_code: code },
      });
      setSummary(r);
      setStep('validated');
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await api<RestoreApplyResponse>('/api/recovery/apply', {
        method: 'POST',
        body: { pending_id: pendingId },
      });
      setApplied(r);
      setStep('applied');
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const restart = () => {
    setStep('select');
    setFile(null);
    setInspect(null);
    setRecoveryPin('');
    setChallenge(null);
    setResponseCode('');
    setSummary(null);
    setApplied(null);
    setError(null);
  };

  return (
    <div className="stack" style={{ gap: 14 }}>
      {error && <Msg kind="error">{error}</Msg>}

      {step === 'select' && (
        <>
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <div>
              <strong>Restaurar reemplaza la base actual.</strong> Si la base está abierta, AulaMX crea primero un respaldo de seguridad
              automático. Para restaurar necesitas el archivo <code>.aulamx</code> y, si tiene custodia, la app custodian en el otro
              dispositivo.
            </div>
          </div>
          <div
            className="card card-pad"
            style={{ borderStyle: 'dashed', textAlign: 'center', cursor: 'pointer' }}
            onClick={() => inputRef.current?.click()}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const f = e.dataTransfer.files?.[0];
              if (f) {
                setFile(f);
                void upload(f);
              }
            }}
          >
            <div className="empty-state" style={{ padding: '18px 10px' }}>
              <div className="ico">
                {busy ? <Loader2 size={24} className="spin" /> : <FileUp size={26} />}
              </div>
              <h3>{file ? file.name : 'Selecciona o arrastra tu respaldo .aulamx'}</h3>
              <p>El archivo se valida antes de tocar la base de datos. Nada se aplica hasta que lo confirmes.</p>
              <button type="button" className="btn btn-primary" disabled={busy} onClick={(e) => { e.stopPropagation(); inputRef.current?.click(); }}>
                <Upload size={16} /> Elegir archivo
              </button>
            </div>
            <input
              ref={inputRef}
              type="file"
              accept=".aulamx,application/octet-stream"
              style={{ display: 'none' }}
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) {
                  setFile(f);
                  void upload(f);
                }
                e.target.value = '';
              }}
            />
          </div>
          <div className="hint">
            Formato esperado: archivo cifrado de AulaMX (extensión <code>.aulamx</code>). Los respaldos se crean desde Respaldos o
            automáticamente cada día.
          </div>
        </>
      )}

      {step !== 'select' && inspect && (
        <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
          <div className="row" style={{ alignItems: 'flex-start' }}>
            <div className="report-icon" style={{ background: 'var(--blue-bg)', color: 'var(--blue-fg)' }}>
              <DatabaseBackup size={19} />
            </div>
            <div style={{ flex: 1, minWidth: 0 }}>
              <strong>{inspect.backup.filename || file?.name || 'Respaldo AulaMX'}</strong>
              <div className="small muted">
                {inspect.backup.school} · Ciclo {inspect.backup.ciclo_escolar} · {new Date(inspect.backup.created_at).toLocaleString('es-MX')}
              </div>
              <div className="tiny muted mt-1">
                {inspect.backup.label} · {(inspect.backup.size_bytes / 1024).toFixed(1)} KB · SHA-256 {inspect.backup.sha256.slice(0, 16)}…
              </div>
            </div>
            <span className="badge badge-green">Archivo íntegro</span>
          </div>
        </div>
      )}

      {step === 'inspect' && inspect && (
        <>
          <div className={`callout ${inspect.has_custodian_recovery ? 'callout-info' : inspect.same_vault ? 'callout-warn' : 'callout-danger'}`}>
            {inspect.has_custodian_recovery ? <ShieldCheck size={18} /> : <AlertTriangle size={18} />}
            <span>{inspect.mensaje}</span>
          </div>
          <div className="stack" style={{ gap: 9 }}>
            {inspect.has_custodian_recovery && (
              <>
                <div className="field">
                  <label htmlFor="recovery-pin">Clave de autorización de recuperación *</label>
                  <input
                    id="recovery-pin"
                    className="input"
                    type="password"
                    value={recoveryPin}
                    onChange={(e) => setRecoveryPin(e.target.value)}
                    placeholder="Mínimo 10 caracteres"
                    autoComplete="new-password"
                    disabled={busy}
                  />
                  <div className="hint mt-1">
                    Elige una clave de al menos 10 caracteres. La usarás en este paso y teclearás la <strong>misma</strong> en la app custodia al responder el reto; no se guarda en el respaldo.
                  </div>
                </div>
                <button type="button" className="btn btn-primary" onClick={askChallenge} disabled={busy}>
                  {busy ? <Loader2 size={16} className="spin" /> : <KeyRound size={16} />} Generar reto autenticado para la app custodia
                </button>
              </>
            )}
            {mode === 'online' && inspect.same_vault && !inspect.has_custodian_recovery && (
              <button type="button" className="btn btn-primary" onClick={() => sendResponse('ACTUAL')} disabled={busy}>
                {busy ? <Loader2 size={16} className="spin" /> : <ShieldCheck size={16} />} Restaurar con la sesión actual del director
              </button>
            )}
            {!inspect.has_custodian_recovery && (!inspect.same_vault || mode === 'locked') && (
              <div className="callout callout-danger">
                <AlertTriangle size={18} />
                <span>
                  Este respaldo no tiene llave de custodia y la base actual no permite recuperar su clave. No es posible restaurarlo en
                  este equipo. Usa un respaldo con custodia o la instalación original.
                </span>
              </div>
            )}
            <button type="button" className="btn btn-ghost" onClick={restart} disabled={busy}>
              <ArrowLeft size={15} /> Elegir otro archivo
            </button>
          </div>
        </>
      )}

      {step === 'challenge' && challenge && (
        <>
          <div className="callout callout-info">
            <KeyRound size={18} />
            <span>{challenge.instructions}</span>
          </div>
          <div>
            <div className="field-label mb-2">1. Reto para la app custodia</div>
            <CodeBox text={challenge.challenge_code} label="Reto" />
            <div className="hint mt-1">
              Vence: {new Date(challenge.expires_at).toLocaleString('es-MX')} · Huella de custodia: <code>{challenge.custodian_key_id}</code>
            </div>
          </div>
          <div className="row row-wrap">
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy || !responseCode.trim()}
              onClick={() => sendResponse(responseCode)}
            >
              {busy ? <Loader2 size={16} className="spin" /> : <ShieldCheck size={16} />} Validar respuesta
            </button>
            <button type="button" className="btn btn-ghost" onClick={restart} disabled={busy}>
              <ArrowLeft size={15} /> Empezar de nuevo
            </button>
          </div>
        </>
      )}

      {(step === 'challenge' || step === 'respond') && challenge && (
        <div>
          <div className="field-label mb-2">2. Pega aquí la respuesta de la app custodia</div>
          <textarea
            className="textarea code-box"
            style={{ minHeight: 76, fontSize: 12.5 }}
            placeholder="AMXR2.…"
            value={responseCode}
            onChange={(e) => setResponseCode(e.target.value)}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
          />
        </div>
      )}

      {step === 'validated' && summary && (
        <>
          <div className="callout callout-success">
            <CheckCircle2 size={18} />
            <div>
              <strong>Respaldo verificado.</strong> La integridad, el esquema, la custodia y las credenciales son compatibles.
            </div>
          </div>
          <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
            <div className="form-grid">
              <div><span className="tiny muted">Plantel</span><div className="strong">{summary.school}</div></div>
              <div><span className="tiny muted">CCT</span><div className="strong">{summary.cct}</div></div>
              <div><span className="tiny muted">Ciclo</span><div className="strong">{summary.ciclo_escolar}</div></div>
              <div><span className="tiny muted">Creado</span><div className="strong">{new Date(summary.created_at).toLocaleString('es-MX')}</div></div>
              <div><span className="tiny muted">Alumnos</span><div className="strong">{summary.students}</div></div>
              <div><span className="tiny muted">Grupos</span><div className="strong">{summary.classrooms}</div></div>
              <div><span className="tiny muted">Usuarios</span><div className="strong">{summary.users}</div></div>
              <div><span className="tiny muted">Calificaciones</span><div className="strong">{summary.grades}</div></div>
            </div>
          </div>
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <span>
              Al aplicar, la base actual se reemplaza y se cierran todas las sesiones. Después inicia sesión con las credenciales que
              tenía la copia restaurada.
            </span>
          </div>
          <div className="row row-wrap">
            <button type="button" className="btn btn-primary" onClick={apply} disabled={busy}>
              {busy ? <Loader2 size={16} className="spin" /> : <ShieldCheck size={16} />} Aplicar restauración
            </button>
            <button type="button" className="btn btn-ghost" onClick={onClose} disabled={busy}>
              Cancelar
            </button>
          </div>
        </>
      )}

      {step === 'applied' && applied && (
        <>
          <div className="callout callout-success">
            <CheckCircle2 size={18} />
            <div>
              <strong>Restauración completada.</strong> {applied.mensaje}
            </div>
          </div>
          <button type="button" className="btn btn-primary" onClick={onApplied}>
            Continuar al inicio de sesión
          </button>
        </>
      )}
    </div>
  );
}
