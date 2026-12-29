// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Clock3,
  FileImage,
  ShieldCheck,
  UsersRound,
  XCircle,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type {
  AuthorityEvidence,
  Rol,
  SignRequestSignOutcome,
  SignRequestSummary,
} from '../types';
import {
  Field,
  Modal,
  Msg,
  Spinner,
} from './ui';
import {
  requestActionLabel,
  requestKindLabel,
  requestTargetLabel,
} from './AuthorityActs';
import { ROL_LABEL, fmtDateTime } from '../utils';

const WITNESS_ROLES: Rol[] = ['docente', 'secretaria', 'subdirector'];

export function WitnessPopupHost() {
  const { session } = useAuth();
  const toast = useToast();
  const [pending, setPending] = useState<SignRequestSummary[]>([]);
  const [postponed, setPostponed] = useState<number[]>([]);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [password, setPassword] = useState('');
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmReject, setConfirmReject] = useState(false);
  const [evidence, setEvidence] = useState<AuthorityEvidence | null>(null);
  const [evidenceLoading, setEvidenceLoading] = useState(false);
  const [evidenceError, setEvidenceError] = useState<string | null>(null);
  const busyRef = useRef(false);

  const rol = session?.user.rol;
  const eligible = !!rol && WITNESS_ROLES.includes(rol) && !session?.user.must_change_password;

  const poll = useCallback(async () => {
    if (!eligible || busyRef.current) return;
    try {
      const list = await api<SignRequestSummary[]>('/api/authority/sign-requests/pending', { silent401: true });
      setPending(list);
    } catch {
      // Si la base se bloquea o la sesión caduca, el manejador global de sesión actúa.
    }
  }, [eligible]);

  useEffect(() => {
    if (!eligible) {
      setPending([]);
      return;
    }
    void poll();
    const id = window.setInterval(() => void poll(), 2500);
    const onVisible = () => {
      if (document.visibilityState === 'visible') void poll();
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      window.clearInterval(id);
      document.removeEventListener('visibilitychange', onVisible);
    };
  }, [eligible, poll]);

  const available = useMemo(
    () => pending.filter((r) => !postponed.includes(r.id)),
    [pending, postponed],
  );

  useEffect(() => {
    if (!eligible) {
      setActiveId(null);
      return;
    }
    if (activeId !== null) {
      // Si la solicitud activa ya no está pendiente (fue rechazada, expiró o la firmó otro), cerrar.
      if (!available.some((r) => r.id === activeId)) {
        setActiveId(null);
        setPassword('');
        setReason('');
        setConfirmReject(false);
        setError(null);
      }
      return;
    }
    if (available.length > 0) {
      setActiveId(available[0].id);
    }
  }, [available, activeId, eligible]);

  const active = useMemo(
    () => (activeId !== null ? available.find((r) => r.id === activeId) ?? null : null),
    [activeId, available],
  );

  // Cargar evidencia al abrir una solicitud que la tenga.
  useEffect(() => {
    setEvidence(null);
    setEvidenceError(null);
    if (!active || !active.evidence_disponible) return;
    let cancelled = false;
    setEvidenceLoading(true);
    (async () => {
      try {
        const ev = await api<AuthorityEvidence>(`/api/authority/sign-requests/${active.id}/evidence`, { silent401: true });
        if (!cancelled) setEvidence(ev);
      } catch (e) {
        if (!cancelled) setEvidenceError((e as Error).message);
      } finally {
        if (!cancelled) setEvidenceLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [active?.id, active?.evidence_disponible]);

  if (!eligible || !active) return null;

  const firmas = active.firmas.filter((f) => f.decision === 'firmada');
  const evSrc = evidence ? `data:${evidence.mime};base64,${evidence.base64}` : null;

  const postpone = () => {
    if (busy) return;
    setPostponed((xs) => [...xs, active.id]);
    setActiveId(null);
    setPassword('');
    setReason('');
    setConfirmReject(false);
    setError(null);
  };

  const submitSign = async (approve: boolean) => {
    if (!password) {
      setError(`Escribe tu contraseña para ${approve ? 'firmar' : 'rechazar'} la solicitud.`);
      return;
    }
    setBusy(true);
    busyRef.current = true;
    setError(null);
    try {
      const outcome = await api<SignRequestSignOutcome>(`/api/authority/sign-requests/${active.id}/sign`, {
        method: 'POST',
        body: { password, approve, reason: reason.trim() || null },
        silent401: true,
      });
      toast.success(outcome.mensaje);
      setPending((xs) => xs.filter((r) => r.id !== active.id));
      setActiveId(null);
      setPassword('');
      setReason('');
      setConfirmReject(false);
      void poll();
    } catch (e) {
      setError((e as Error).message);
      void poll();
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };

  return (
    <Modal
      open={!!active}
      onClose={postpone}
      title="Solicitud de firma como testigo"
      subtitle="Revisa el acto y la evidencia. Tu firma quedará registrada con tu cuenta, rol, fecha y hora."
      size="lg"
      dismissible={!busy}
      footer={
        confirmReject ? (
          <>
            <button type="button" className="btn btn-secondary" onClick={() => setConfirmReject(false)} disabled={busy}>
              Volver
            </button>
            <button type="button" className="btn btn-danger" onClick={() => void submitSign(false)} disabled={busy}>
              {busy ? <Spinner size={15} /> : <XCircle size={16} />} Confirmar rechazo
            </button>
          </>
        ) : (
          <>
            <button type="button" className="btn btn-secondary" onClick={postpone} disabled={busy}>
              Posponer
            </button>
            <button type="button" className="btn btn-danger" onClick={() => setConfirmReject(true)} disabled={busy}>
              <XCircle size={15} /> Rechazar
            </button>
            <button type="button" className="btn btn-primary" onClick={() => void submitSign(true)} disabled={busy}>
              {busy ? <Spinner size={15} /> : <CheckCircle2 size={16} />} Firmar acto
            </button>
          </>
        )
      }
    >
      <div className="stack" style={{ gap: 12 }}>
        <div className="callout callout-info">
          <ShieldCheck size={18} />
          <div>
            <strong>{requestKindLabel(active.kind)} · {requestActionLabel(active.action)}</strong>
            <div className="small" style={{ marginTop: 4 }}>
              Promovido por <strong>{active.actor_username}</strong> ({ROL_LABEL[active.actor_rol as Rol] ?? active.actor_rol}) ·
              solicitud #{active.id}
            </div>
          </div>
        </div>

        <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
          <div className="form-grid">
            <div>
              <div className="field-label">Persona o cuenta</div>
              <div className="small strong">{requestTargetLabel(active)}</div>
            </div>
            <div>
              <div className="field-label">Vence</div>
              <div className="small"><Clock3 size={13} style={{ verticalAlign: -2, marginRight: 4 }} />{fmtDateTime(active.expires_at)}</div>
            </div>
            {active.motivo && (
              <div style={{ gridColumn: '1 / -1' }}>
                <div className="field-label">Motivo o referencia</div>
                <div className="small">{active.motivo}</div>
              </div>
            )}
            {active.doc_ref && (
              <div>
                <div className="field-label">Referencia del oficio</div>
                <div className="small">{active.doc_ref}</div>
              </div>
            )}
            {active.doc_resguardo && (
              <div>
                <div className="field-label">Resguardo del original</div>
                <div className="small">{active.doc_resguardo}</div>
              </div>
            )}
          </div>
        </div>

        {active.evidence_disponible && (
          <div>
            <div className="field-label" style={{ marginBottom: 6 }}>
              <FileImage size={14} style={{ verticalAlign: -2, marginRight: 4 }} /> Evidencia fotográfica del oficio
            </div>
            {evidenceLoading && <div className="tiny muted"><Spinner size={13} /> Cargando evidencia…</div>}
            {evidenceError && <Msg kind="error">{evidenceError}</Msg>}
            {evSrc && (
              <div className="witness-evidence">
                <img src={evSrc} alt="Evidencia adjunta a la solicitud" />
                <div className="tiny muted" style={{ wordBreak: 'break-all' }}>SHA-256: {evidence?.sha256}</div>
              </div>
            )}
          </div>
        )}

        {firmas.length > 0 && (
          <div className="callout callout-info" style={{ borderColor: 'var(--primary)' }}>
            <UsersRound size={18} />
            <div>
              {firmas.map((f) => (
                <div key={f.username} className="small">
                  <strong>{f.username}</strong> ({ROL_LABEL[f.rol as Rol] ?? f.rol}) ya firmó · {fmtDateTime(f.signed_at)}
                </div>
              ))}
              <div className="hint">Falta {Math.max(0, 2 - firmas.length)} firma de testigo para habilitar la ejecución del acto.</div>
            </div>
          </div>
        )}

        {error && <Msg kind="error">{error}</Msg>}

        {confirmReject ? (
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <div>
              <strong>¿Rechazar la solicitud?</strong> La solicitud quedará cerrada y no podrá ejecutarse; quien la creó deberá emitir una nueva.
              Si quieres, escribe abajo el motivo del rechazo.
            </div>
          </div>
        ) : (
          <div className="callout callout-info">
            <AlertTriangle size={18} />
            <div>
              Al firmar con tu contraseña en tu propia ventana confirmas que revisaste el acto. No compartas tu contraseña ni firmes solicitudes
              que no hayas revisado.
            </div>
          </div>
        )}

        <Field label="Contraseña de tu cuenta (para firmar o rechazar)">
          <input
            className="input"
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="current-password"
            placeholder="Tu contraseña personal"
            disabled={busy}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !confirmReject) {
                e.preventDefault();
                void submitSign(true);
              }
            }}
          />
        </Field>
        {confirmReject && (
          <Field label="Motivo del rechazo (opcional)">
            <textarea
              className="textarea"
              value={reason}
              maxLength={300}
              onChange={(e) => setReason(e.target.value)}
              disabled={busy}
              placeholder="Ej. No corresponde al oficio presentado…"
              style={{ minHeight: 58 }}
            />
          </Field>
        )}
      </div>
    </Modal>
  );
}
