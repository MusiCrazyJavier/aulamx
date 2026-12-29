// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Camera,
  CheckCircle2,
  FileImage,
  KeyRound,
  RefreshCw,
  ShieldCheck,
  Trash2,
  UserMinus,
  UserPlus,
  UsersRound,
  XCircle,
} from 'lucide-react';
import { api } from '../api';
import type {
  AuthorityManagementResult,
  DirectorAssignmentResult,
  RescueCandidates,
  Rol,
  SignRequestExecution,
  SignRequestSummary,
} from '../types';
import { CodeBox, CopyButton, EmptyState, Field, Modal, Msg, Spinner, cx } from './ui';
import { ROL_LABEL, fmtDateTime } from '../utils';

export interface StaffOption {
  id: number;
  username: string;
  nombre: string;
  rol: Rol;
  activo: boolean;
  cargo?: string | null;
  pendiente_activacion?: boolean;
  must_change_password?: boolean;
  puede_testificar?: boolean;
}

export interface ActCommonState {
  motivo: string;
  doc_ref: string;
  doc_resguardo: string;
  evidence_base64: string | null;
  evidence_name: string;
}

export const EMPTY_ACT_COMMON: ActCommonState = {
  motivo: '',
  doc_ref: '',
  doc_resguardo: '',
  evidence_base64: null,
  evidence_name: '',
};

async function imageToResizedDataUrl(file: File, maxSide = 1600, quality = 0.84): Promise<string> {
  if (!file.type.startsWith('image/')) {
    throw new Error('Selecciona una fotografía o escaneo en formato de imagen (JPG, PNG o WebP).');
  }
  if (file.size > 20 * 1024 * 1024) {
    throw new Error('La imagen original excede 20 MB. Toma una foto o escaneo más ligero.');
  }
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.decoding = 'async';
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error('No se pudo leer la imagen seleccionada.'));
      img.src = url;
    });
    const w = img.naturalWidth;
    const h = img.naturalHeight;
    if (!w || !h) throw new Error('La imagen no tiene dimensiones válidas.');
    const scale = Math.min(1, maxSide / Math.max(w, h));
    const nw = Math.max(1, Math.round(w * scale));
    const nh = Math.max(1, Math.round(h * scale));
    const canvas = document.createElement('canvas');
    canvas.width = nw;
    canvas.height = nh;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('No se pudo procesar la imagen en este dispositivo.');
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, nw, nh);
    ctx.drawImage(img, 0, 0, nw, nh);
    return canvas.toDataURL('image/jpeg', quality);
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function commonBody(c: ActCommonState) {
  return {
    motivo: c.motivo.trim(),
    doc_ref: c.doc_ref.trim(),
    doc_resguardo: c.doc_resguardo.trim(),
    evidence_base64: c.evidence_base64,
  };
}

export function ActCommonFields({
  value,
  onChange,
}: {
  value: ActCommonState;
  onChange: (patch: Partial<ActCommonState>) => void;
}) {
  const fileRef = useRef<HTMLInputElement | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const onFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setBusy(true);
    setErr(null);
    try {
      const dataUrl = await imageToResizedDataUrl(file);
      onChange({ evidence_base64: dataUrl, evidence_name: file.name });
    } catch (error) {
      setErr((error as Error).message);
    } finally {
      setBusy(false);
      if (fileRef.current) fileRef.current.value = '';
    }
  };

  return (
    <div className="stack" style={{ gap: 12 }}>
      <div className="form-grid">
        <Field label="Referencia del oficio (opcional)" hint="Oficio, memorándum o acuerdo que respalda el acto.">
          <input
            className="input"
            value={value.doc_ref}
            maxLength={200}
            onChange={(e) => onChange({ doc_ref: e.target.value })}
            placeholder="Ej. OFICIO/SEC/2026-0142"
          />
        </Field>
        <Field label="Nota de ubicación del original (opcional)" hint="Dónde queda resguardado el documento físico.">
          <input
            className="input"
            value={value.doc_resguardo}
            maxLength={240}
            onChange={(e) => onChange({ doc_resguardo: e.target.value })}
            placeholder="Ej. Carpeta de actas, archivo escolar, libro 2, faja 4"
          />
        </Field>
      </div>
      <Field label="Motivo o referencia administrativa (opcional)">
        <textarea
          className="textarea"
          value={value.motivo}
          maxLength={1000}
          onChange={(e) => onChange({ motivo: e.target.value })}
          placeholder="Ej. Asignación de director(a) por ausencia definitiva del titular anterior…"
          style={{ minHeight: 62 }}
        />
      </Field>
      <div className="field">
        <label>Fotografía o escaneo del oficio (opcional)</label>
        <div className="evidence-picker">
          {value.evidence_base64 ? (
            <div className="evidence-preview">
              <img src={value.evidence_base64} alt="Evidencia del oficio adjunta" />
              <div className="evidence-preview-meta">
                <FileImage size={16} />
                <span>{value.evidence_name || 'Imagen adjunta'}</span>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => onChange({ evidence_base64: null, evidence_name: '' })}
                >
                  <Trash2 size={14} /> Quitar
                </button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              className="evidence-drop"
              onClick={() => fileRef.current?.click()}
              disabled={busy}
            >
              {busy ? <Spinner size={18} /> : <Camera size={20} />}
              <span>
                <strong>{busy ? 'Procesando imagen…' : 'Adjuntar fotografía o escaneo'}</strong>
                <small>Opcional · JPG, PNG o WebP · se guarda cifrada solo en la base local</small>
              </span>
            </button>
          )}
          <input
            ref={fileRef}
            type="file"
            accept="image/*"
            capture="environment"
            style={{ display: 'none' }}
            onChange={(e) => void onFile(e)}
          />
        </div>
        {err && <Msg kind="error">{err}</Msg>}
        <div className="hint">
          La app no valida la autenticidad del documento. Los testigos verán la evidencia antes de firmar; no se sincroniza a un servidor central ni se incluye en la exportación abierta.
        </div>
      </div>
    </div>
  );
}

function validUsername(u: string) {
  return /^[a-z0-9._-]{3,32}$/.test(u.trim().toLowerCase());
}

// ---------------------------------------------------------------------------
// Utilidades de solicitudes
// ---------------------------------------------------------------------------

export function requestKindLabel(kind: string): string {
  if (kind === 'director') return 'Acto de dirección';
  if (kind === 'authority') return 'Cuenta de autoridad';
  if (kind === 'rescue') return 'Rescate local de autoridad';
  return 'Acto de autoridad';
}

export function requestActionLabel(action: string): string {
  switch (action) {
    case 'promover':
      return 'Asignar / promover director(a)';
    case 'crear':
      return 'Crear cuenta';
    case 'restituir':
      return 'Restituir director(a)';
    case 'cesar':
      return 'Cesar autoridad';
    case 'reactivar':
      return 'Reactivar autoridad';
    case 'codigo':
      return 'Nuevo código de activación';
    case 'rescate':
      return 'Rescate de autoridad';
    default:
      return action;
  }
}

export function requestTargetLabel(req: Pick<SignRequestSummary, 'target_nombre' | 'target_username'>): string {
  if (!req.target_nombre && !req.target_username) return '—';
  return `${req.target_nombre || req.target_username}${req.target_username ? ` (@${req.target_username})` : ''}`;
}

export function requestStatusBadge(status: SignRequestSummary['status']): { label: string; cls: string } {
  switch (status) {
    case 'pendiente':
      return { label: 'Esperando firmas', cls: 'badge-amber' };
    case 'firmada':
      return { label: '2 firmas · lista para ejecutar', cls: 'badge-green' };
    case 'ejecutando':
      return { label: 'Ejecutando…', cls: 'badge-teal' };
    case 'ejecutada':
      return { label: 'Ejecutada', cls: 'badge-green' };
    case 'rechazada':
      return { label: 'Rechazada por testigo', cls: 'badge-red' };
    case 'cancelada':
      return { label: 'Cancelada', cls: 'badge-gray' };
    case 'expirada':
      return { label: 'Expirada', cls: 'badge-gray' };
    default:
      return { label: status, cls: 'badge-gray' };
  }
}

function useMyRequests(active: boolean, pollMs = 2000) {
  const [requests, setRequests] = useState<SignRequestSummary[]>([]);
  const [loading, setLoading] = useState(active);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const data = await api<SignRequestSummary[]>('/api/authority/sign-requests/mine', { silent401: true });
      setRequests(data);
      setError(null);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!active) return;
    void load();
    const id = window.setInterval(() => void load(), pollMs);
    return () => window.clearInterval(id);
  }, [active, load, pollMs]);

  return { requests, loading, error, reload: load };
}

export function RecoveryCodesBox({ codes }: { codes: string[] }) {
  return (
    <div className="recovery-codes-box">
      <div className="callout callout-warn">
        <AlertTriangle size={18} />
        <div>
          <strong>Guarda estos códigos de recuperación ahora.</strong> Se muestran una sola vez; AulaMX solo
          guarda sus hashes. Cada código sirve una vez para restablecer tu contraseña si la olvidas. Imprímelos
          o anótalos en un lugar seguro y no los compartas.
        </div>
      </div>
      <div className="recovery-code-list">
        {codes.map((c) => (
          <code key={c}>{c}</code>
        ))}
      </div>
      <div className="row row-wrap">
        <CopyButton text={codes.join('\n')} label="Copiar todos los códigos" />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Modal de solicitud de acto sobre la dirección (sin contraseñas de testigos)
// ---------------------------------------------------------------------------

export function DirectorActModal({
  open,
  mode,
  staff,
  onClose,
  onRequestCreated,
}: {
  open: boolean;
  mode: 'autoridad' | 'director';
  staff: StaffOption[];
  onClose: () => void;
  onRequestCreated: (req: SignRequestSummary) => void;
}) {
  const [accion, setAccion] = useState<'promover' | 'crear' | 'restituir'>('promover');
  const [targetId, setTargetId] = useState('');
  const [username, setUsername] = useState('');
  const [nombre, setNombre] = useState('');
  const [common, setCommon] = useState<ActCommonState>(EMPTY_ACT_COMMON);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const candidatos = useMemo(
    () => staff.filter((s) => ['docente', 'subdirector'].includes(s.rol) && s.activo),
    [staff],
  );
  const directoresInactivos = useMemo(() => staff.filter((s) => s.rol === 'director' && !s.activo), [staff]);
  const currentDirector = useMemo(() => staff.find((s) => s.rol === 'director' && s.activo), [staff]);

  useEffect(() => {
    if (!open) return;
    setAccion('promover');
    setTargetId('');
    setUsername('');
    setNombre('');
    setCommon(EMPTY_ACT_COMMON);
    setError(null);
    setBusy(false);
  }, [open]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (accion !== 'crear' && !targetId) {
      setError(accion === 'promover' ? 'Selecciona al docente o subdirector(a) que será director(a).' : 'Selecciona al director(a) inhabilitado(a) a restituir.');
      return;
    }
    if (accion === 'promover') {
      const target = candidatos.find((d) => d.id === Number(targetId));
      if (!target) {
        setError('Solo puede promoverse a un docente o subdirector(a) activo.');
        return;
      }
    }
    if (accion === 'restituir') {
      const target = directoresInactivos.find((d) => d.id === Number(targetId));
      if (!target) {
        setError('Solo puede restituirse a un director(a) inhabilitado(a).');
        return;
      }
    }
    if (accion === 'crear') {
      if (!validUsername(username)) {
        setError('El usuario del nuevo director(a) debe tener de 3 a 32 caracteres: minúsculas, números, punto, guion o guion bajo.');
        return;
      }
      if (!nombre.trim()) {
        setError('Escribe el nombre completo del nuevo director(a).');
        return;
      }
    }
    setBusy(true);
    setError(null);
    try {
      const body = {
        accion,
        user_id: accion === 'crear' ? null : Number(targetId),
        username: accion === 'crear' ? username.trim().toLowerCase() : null,
        nombre: accion === 'crear' ? nombre.trim() : null,
        ...commonBody(common),
      };
      const req = await api<SignRequestSummary>('/api/authority/sign-requests/director', { method: 'POST', body });
      onRequestCreated(req);
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  const currentName = accion === 'restituir' ? directoresInactivos.find((d) => d.id === Number(targetId)) : null;

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title={mode === 'director' ? 'Solicitar entrega voluntaria de la dirección' : accion === 'restituir' ? 'Solicitar restitución de director(a)' : 'Solicitar asignación de director(a)'}
      subtitle="El acto se enviará a dos testigos activos para que lo firmen desde su propia sesión. Nadie teclea contraseñas ajenas."
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="director-act-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : <ShieldCheck size={16} />} Enviar solicitud a testigos
          </button>
        </>
      }
    >
      <form id="director-act-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        {mode === 'director' && (
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <span>
              Al ejecutarse la entrega, <strong>{currentDirector?.nombre ?? 'tu cuenta'}</strong> quedará inhabilitada como director(a).
              El nuevo titular recibirá una contraseña temporal y deberá cambiarla al ingresar. Tu sesión se cerrará al ejecutar el acto.
            </span>
          </div>
        )}
        <div className="callout callout-info">
          <UsersRound size={18} />
          <span>
            <strong>Cómo se firma.</strong> Al enviar la solicitud, los testigos que tengan su sesión abierta en la escuela recibirán un
            aviso emergente para revisar el acto y firmar con su propia contraseña. Cuando existan dos firmas, podrás ejecutar el acto.
          </span>
        </div>
        <div className="field">
          <label>Acción *</label>
          <div className="segmented soft" role="tablist" aria-label="Acción de dirección">
            <button type="button" className={cx('seg-btn', accion === 'promover' && 'active')} onClick={() => { setAccion('promover'); setTargetId(''); }} disabled={busy}>
              Promover docente o subdirección
            </button>
            <button type="button" className={cx('seg-btn', accion === 'crear' && 'active')} onClick={() => { setAccion('crear'); setTargetId(''); }} disabled={busy}>
              Nueva cuenta
            </button>
            {mode === 'autoridad' && (
              <button type="button" className={cx('seg-btn', accion === 'restituir' && 'active')} onClick={() => { setAccion('restituir'); setTargetId(''); }} disabled={busy}>
                Restituir director(a)
              </button>
            )}
          </div>
        </div>

        {accion === 'promover' && (
          <Field label="Docente o subdirector(a) que asumirá la dirección *" hint="Solo se listan docentes y subdirección activos. El director(a) anterior quedará inhabilitado(a) y podrá restituirse después.">
            <select className="select" value={targetId} onChange={(e) => setTargetId(e.target.value)} disabled={busy}>
              <option value="">Selecciona una cuenta…</option>
              {candidatos.map((d) => (
                <option key={d.id} value={d.id}>{d.nombre} · {ROL_LABEL[d.rol]} (@{d.username})</option>
              ))}
            </select>
          </Field>
        )}

        {accion === 'restituir' && (
          <Field label="Director(a) inhabilitado(a) a restituir *" hint="Al restituirlo se inhabilita a la persona que dirige actualmente.">
            <select className="select" value={targetId} onChange={(e) => setTargetId(e.target.value)} disabled={busy}>
              <option value="">Selecciona una cuenta inhabilitada…</option>
              {directoresInactivos.map((d) => (
                <option key={d.id} value={d.id}>{d.nombre} (@{d.username})</option>
              ))}
            </select>
            {directoresInactivos.length === 0 && <div className="hint">No hay cuentas de director(a) inhabilitadas para restituir.</div>}
            {currentName && <div className="hint">Se asignará contraseña temporal a {currentName.nombre}.</div>}
          </Field>
        )}

        {accion === 'crear' && (
          <div className="form-grid">
            <Field label="Nombre completo del nuevo director(a) *">
              <input className="input" value={nombre} onChange={(e) => setNombre(e.target.value)} maxLength={120} disabled={busy} placeholder="Nombre y apellidos" />
            </Field>
            <Field label="Usuario *" hint="Solo minúsculas, números, punto, guion o guion bajo.">
              <input className="input" value={username} onChange={(e) => setUsername(e.target.value.toLowerCase().replace(/\s/g, ''))} maxLength={32} disabled={busy} autoCapitalize="none" spellCheck={false} placeholder="Ej. director.nuevo" />
            </Field>
          </div>
        )}

        <ActCommonFields value={common} onChange={(p) => setCommon((c) => ({ ...c, ...p }))} />

        <div className="hint">
          <strong>Constancia e historial:</strong> las dos firmas quedarán registradas con fecha, hora y cuenta del testigo. El resultado (contraseña temporal) se mostrará una sola vez al ejecutar el acto.
        </div>
      </form>
    </Modal>
  );
}

// ---------------------------------------------------------------------------
// Modal de solicitud de gestión de cuentas de autoridad
// ---------------------------------------------------------------------------

export function AuthorityAccountModal({
  open,
  action,
  target,
  onClose,
  onRequestCreated,
}: {
  open: boolean;
  action: 'crear' | 'cesar' | 'reactivar' | 'codigo';
  target?: StaffOption | null;
  onClose: () => void;
  onRequestCreated: (req: SignRequestSummary) => void;
}) {
  const [username, setUsername] = useState('');
  const [nombre, setNombre] = useState('');
  const [cargo, setCargo] = useState('');
  const [common, setCommon] = useState<ActCommonState>(EMPTY_ACT_COMMON);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setUsername('');
    setNombre('');
    setCargo('');
    setCommon(EMPTY_ACT_COMMON);
    setError(null);
    setBusy(false);
  }, [open, action, target?.id]);

  const title =
    action === 'crear'
      ? 'Solicitar nueva cuenta de autoridad'
      : action === 'cesar'
        ? `Solicitar cese de autoridad · ${target?.nombre ?? ''}`
        : action === 'reactivar'
          ? `Solicitar reactivación de autoridad · ${target?.nombre ?? ''}`
          : `Solicitar nuevo código de activación · ${target?.nombre ?? ''}`;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (action === 'crear') {
      if (!validUsername(username)) {
        setError('El usuario de la autoridad debe tener de 3 a 32 caracteres: minúsculas, números, punto, guion o guion bajo.');
        return;
      }
      if (!nombre.trim()) {
        setError('Escribe el nombre completo de la autoridad.');
        return;
      }
      if (!cargo.trim()) {
        setError('Indica el cargo de la autoridad (supervisor, jefa de sector, encargada…).');
        return;
      }
    } else if (!target) {
      setError('No se indicó la cuenta de autoridad objetivo.');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const body = {
        accion: action,
        user_id: action === 'crear' ? null : target?.id ?? null,
        username: action === 'crear' ? username.trim().toLowerCase() : null,
        nombre: action === 'crear' ? nombre.trim() : null,
        cargo: action === 'crear' ? cargo.trim() : null,
        ...commonBody(common),
      };
      const req = await api<SignRequestSummary>('/api/authority/sign-requests/authority', { method: 'POST', body });
      onRequestCreated(req);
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
      title={title}
      subtitle="El acto se enviará a dos testigos activos para que lo firmen desde su propia sesión."
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="authority-account-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : action === 'cesar' ? <UserMinus size={16} /> : action === 'crear' ? <UserPlus size={16} /> : <KeyRound size={16} />}
            Enviar solicitud a testigos
          </button>
        </>
      }
    >
      <form id="authority-account-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        <div className="callout callout-info">
          <UsersRound size={18} />
          <span>
            <strong>Firma por sesión de testigos.</strong> Los testigos reciben un aviso emergente en su propia ventana abierta y firman con su
            propia contraseña. No compartas ni captures contraseñas ajenas. Cuando existan dos firmas, podrás ejecutar el acto y ver el código de activación una sola vez.
          </span>
        </div>

        {action === 'crear' && (
          <>
            <div className="form-grid">
              <Field label="Nombre completo *">
                <input className="input" value={nombre} onChange={(e) => setNombre(e.target.value)} maxLength={120} disabled={busy} placeholder="Nombre y apellidos" />
              </Field>
              <Field label="Cargo *" hint="Ej. supervisora de zona, jefe de sector, encargada de servicios educativos.">
                <input className="input" value={cargo} onChange={(e) => setCargo(e.target.value)} maxLength={80} disabled={busy} placeholder="Cargo o función" />
              </Field>
              <Field label="Usuario *" hint="Solo minúsculas, números, punto, guion o guion bajo.">
                <input className="input" value={username} onChange={(e) => setUsername(e.target.value.toLowerCase().replace(/\s/g, ''))} maxLength={32} disabled={busy} autoCapitalize="none" spellCheck={false} placeholder="Ej. autoridad.zona" />
              </Field>
            </div>
          </>
        )}

        {action !== 'crear' && target && (
          <div className="callout callout-warn">
            <AlertTriangle size={18} />
            <span>
              {action === 'cesar' && <>Al ejecutarse, la cuenta <strong>{target.nombre}</strong> (@{target.username}) quedará inhabilitada. Su historial y actos se conservan; podrá reactivarse después con un código nuevo. Debe permanecer al menos una autoridad activada.</>}
              {action === 'reactivar' && <>Al ejecutarse, la cuenta <strong>{target.nombre}</strong> (@{target.username}) se reactivará con un código de activación nuevo; su contraseña anterior dejará de funcionar.</>}
              {action === 'codigo' && <>Al ejecutarse, se invalidará la contraseña actual de <strong>{target.nombre}</strong> (@{target.username}) y se generará un código nuevo de un solo uso, sin caducidad. Debe permanecer al menos otra autoridad activada.</>}
            </span>
          </div>
        )}

        <ActCommonFields value={common} onChange={(p) => setCommon((c) => ({ ...c, ...p }))} />
        <div className="hint">
          Al crear o regenerar un código, el resultado solo se mostrará una vez a quien ejecute el acto. Entrégalo impreso en sobre resellado.
        </div>
      </form>
    </Modal>
  );
}

// ---------------------------------------------------------------------------
// Modal de rescate local de autoridades (break-glass)
// ---------------------------------------------------------------------------

export function RescueActModal({
  open,
  onClose,
  onRequestCreated,
}: {
  open: boolean;
  onClose: () => void;
  onRequestCreated: (req: SignRequestSummary) => void;
}) {
  const [candidates, setCandidates] = useState<RescueCandidates | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<'existente' | 'crear'>('existente');
  const [targetId, setTargetId] = useState('');
  const [username, setUsername] = useState('');
  const [nombre, setNombre] = useState('');
  const [cargo, setCargo] = useState('');
  const [common, setCommon] = useState<ActCommonState>(EMPTY_ACT_COMMON);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setError(null);
    setBusy(false);
    setCommon(EMPTY_ACT_COMMON);
    setTargetId('');
    setUsername('');
    setNombre('');
    setCargo('');
    setLoading(true);
    (async () => {
      try {
        const data = await api<RescueCandidates>('/api/authority/rescue/candidates');
        setCandidates(data);
        if (data.autoridades.length > 0) {
          setMode('existente');
          setTargetId(String(data.autoridades[0].id));
        } else if (data.puede_crear) {
          setMode('crear');
        }
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setLoading(false);
      }
    })();
  }, [open]);

  const canCreate = !!candidates?.puede_crear;
  const hasExisting = (candidates?.autoridades.length ?? 0) > 0;

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (mode === 'existente' && !targetId) {
      setError('Selecciona la cuenta de autoridad a rescatar.');
      return;
    }
    if (mode === 'crear') {
      if (!validUsername(username)) {
        setError('El usuario debe tener de 3 a 32 caracteres: minúsculas, números, punto, guion o guion bajo.');
        return;
      }
      if (!nombre.trim() || !cargo.trim()) {
        setError('Escribe el nombre y el cargo de la autoridad de rescate.');
        return;
      }
    }
    setBusy(true);
    setError(null);
    try {
      const body = {
        accion: 'rescate',
        user_id: mode === 'existente' ? Number(targetId) : null,
        username: mode === 'crear' ? username.trim().toLowerCase() : null,
        nombre: mode === 'crear' ? nombre.trim() : null,
        cargo: mode === 'crear' ? cargo.trim() : null,
        ...commonBody(common),
      };
      const req = await api<SignRequestSummary>('/api/authority/sign-requests/rescue', { method: 'POST', body });
      onRequestCreated(req);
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
      title="Rescate local de autoridades"
      subtitle="Procedimiento de emergencia en el equipo anfitrión cuando ninguna autoridad puede autenticarse. Requiere dos testigos activos."
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="rescue-form" className="btn btn-primary" disabled={busy || loading || !candidates}>
            {busy ? <Spinner size={15} /> : <ShieldCheck size={16} />} Enviar rescate a testigos
          </button>
        </>
      }
    >
      <form id="rescue-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        <div className="callout callout-warn">
          <AlertTriangle size={18} />
          <div>
            <strong>Uso excepcional.</strong> Este rescate solo está disponible en el anfitrión cuando hay cero o una autoridad activada.
            Con dos o más autoridades activadas debe intervenir otra autoridad. El acto requiere dos testigos que firmarán desde su sesión y queda auditado.
            Al ejecutarse se generará un código de activación nuevo o una cuenta de autoridad nueva.
          </div>
        </div>
        {loading ? (
          <div className="loading-block"><Spinner /> Consultando estado de autoridades…</div>
        ) : candidates ? (
          <>
            <div className="small muted">
              Autoridades activadas: <strong>{candidates.autoridades_activadas}</strong>. {candidates.autoridades_activadas === 1
                ? 'Solo se puede regenerar el código de la autoridad activada.'
                : 'Puedes regenerar el código de una cuenta pendiente o crear una cuenta si hay cupo.'}
            </div>
            <div className="field">
              <label>Acción de rescate *</label>
              <div className="segmented soft">
                {hasExisting && (
                  <button type="button" className={cx('seg-btn', mode === 'existente' && 'active')} onClick={() => setMode('existente')} disabled={busy}>
                    Regenerar código
                  </button>
                )}
                {canCreate && (
                  <button type="button" className={cx('seg-btn', mode === 'crear' && 'active')} onClick={() => setMode('crear')} disabled={busy}>
                    Crear autoridad nueva
                  </button>
                )}
              </div>
            </div>
            {mode === 'existente' && (
              <Field label="Cuenta de autoridad a rescatar *" hint="Se invalidará su contraseña actual y se emitirá un código de activación de un solo uso.">
                <select className="select" value={targetId} onChange={(e) => setTargetId(e.target.value)} disabled={busy}>
                  {candidates.autoridades.map((a) => (
                    <option key={a.id} value={a.id}>{a.nombre} (@{a.username}){a.pendiente_activacion ? ' · pendiente de activar' : ' · activada'}</option>
                  ))}
                </select>
              </Field>
            )}
            {mode === 'crear' && (
              <div className="form-grid">
                <Field label="Nombre completo *">
                  <input className="input" value={nombre} onChange={(e) => setNombre(e.target.value)} maxLength={120} disabled={busy} />
                </Field>
                <Field label="Cargo *">
                  <input className="input" value={cargo} onChange={(e) => setCargo(e.target.value)} maxLength={80} disabled={busy} />
                </Field>
                <Field label="Usuario *">
                  <input className="input" value={username} onChange={(e) => setUsername(e.target.value.toLowerCase().replace(/\s/g, ''))} maxLength={32} disabled={busy} autoCapitalize="none" spellCheck={false} />
                </Field>
              </div>
            )}
            <ActCommonFields value={common} onChange={(p) => setCommon((c) => ({ ...c, ...p }))} />
            <div className="hint">Los testigos recibirán un aviso emergente en su ventana abierta para revisar el rescate y firmar con su contraseña.</div>
          </>
        ) : null}
      </form>
    </Modal>
  );
}

// ---------------------------------------------------------------------------
// Progreso de solicitud (polling) y panel de solicitudes propias
// ---------------------------------------------------------------------------

export function SignRequestProgressModal({
  open,
  requestId,
  onClose,
  onExecuted,
}: {
  open: boolean;
  requestId: number | null;
  onClose: () => void;
  onExecuted: (exec: SignRequestExecution) => void;
}) {
  const { requests, error, reload } = useMyRequests(open && !!requestId, 1500);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const request = requestId ? requests.find((r) => r.id === requestId) ?? null : null;

  const execute = async () => {
    if (!requestId) return;
    setBusy(true);
    setActionError(null);
    try {
      const exec = await api<SignRequestExecution>(`/api/authority/sign-requests/${requestId}/execute`, { method: 'POST', body: {} });
      onClose();
      onExecuted(exec);
    } catch (e) {
      setActionError((e as Error).message);
      void reload();
    } finally {
      setBusy(false);
    }
  };

  const cancel = async () => {
    if (!requestId) return;
    setBusy(true);
    setActionError(null);
    try {
      await api(`/api/authority/sign-requests/${requestId}/cancel`, { method: 'POST', body: {} });
      await reload();
    } catch (e) {
      setActionError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  if (!open || !requestId) return null;
  const status = request?.status;
  const firmas = request?.firmas.filter((f) => f.decision === 'firmada') ?? [];

  return (
    <Modal
      open={open}
      onClose={() => { if (!busy) onClose(); }}
      title={request ? `Solicitud #${request.id} · ${requestActionLabel(request.action)}` : `Solicitud #${requestId}`}
      subtitle="Los testigos firman desde su propia sesión. Puedes cerrar esta ventana; la solicitud seguirá en «Solicitudes de acto»."
      size="md"
      dismissible={!busy}
      footer={
        <>
          {request && (status === 'pendiente' || status === 'firmada') && (
            <button type="button" className="btn btn-secondary" onClick={() => void cancel()} disabled={busy}>Cancelar solicitud</button>
          )}
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cerrar</button>
          {status === 'firmada' && (
            <button type="button" className="btn btn-primary" onClick={() => void execute()} disabled={busy}>
              {busy ? <Spinner size={15} /> : <CheckCircle2 size={16} />} Ejecutar acto
            </button>
          )}
        </>
      }
    >
      <div className="stack" style={{ gap: 12 }}>
        {error && <Msg kind="error">{error}</Msg>}
        {actionError && <Msg kind="error">{actionError}</Msg>}
        {!request ? (
          <div className="loading-block"><Spinner /> Cargando solicitud…</div>
        ) : (
          <>
            <div className="row row-wrap">
              <span className={cx('badge', requestStatusBadge(request.status).cls)}>{requestStatusBadge(request.status).label}</span>
              <span className="badge badge-gray">{requestKindLabel(request.kind)}</span>
            </div>
            <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
              <div className="small"><strong>Acción:</strong> {requestActionLabel(request.action)}</div>
              <div className="small"><strong>Persona o cuenta:</strong> {requestTargetLabel(request)}</div>
              {request.motivo && <div className="small"><strong>Motivo:</strong> {request.motivo}</div>}
              {request.doc_ref && <div className="small"><strong>Referencia:</strong> {request.doc_ref}</div>}
              {request.doc_resguardo && <div className="small"><strong>Resguardo:</strong> {request.doc_resguardo}</div>}
              {request.evidence_disponible && <div className="tiny muted">Evidencia adjunta · SHA-256 {request.evidence_sha256}</div>}
            </div>
            {request.status === 'pendiente' && (
              <div className="callout callout-info">
                {firmas.length === 0 ? <UsersRound size={18} /> : <RefreshCw size={18} className="spin" />}
                <div>
                  <strong>Esperando firmas de testigos ({firmas.length}/2).</strong> Los testigos deben tener su sesión abierta en la escuela;
                  verán un aviso emergente y firmarán con su propia contraseña. Esta solicitud vence el {fmtDateTime(request.expires_at)}.
                </div>
              </div>
            )}
            {request.status === 'firmada' && (
              <div className="callout callout-info" style={{ borderColor: 'var(--primary)' }}>
                <CheckCircle2 size={18} />
                <div>
                  <strong>Dos testigos firmaron.</strong> Pulsa <em>Ejecutar acto</em> para aplicarlo. El resultado con contraseña temporal o código de activación se mostrará una sola vez.
                </div>
              </div>
            )}
            {request.status === 'rechazada' && (
              <Msg kind="error">{request.error_message || 'La solicitud fue rechazada por un testigo. Crea una nueva solicitud.'}</Msg>
            )}
            {(request.status === 'expirada' || request.status === 'cancelada') && (
              <Msg kind="error">{request.status === 'expirada' ? 'La solicitud expiró sin dos firmas. Crea una nueva.' : 'La solicitud fue cancelada.'}</Msg>
            )}
            {request.error_message && request.status !== 'rechazada' && (
              <Msg kind="error">{request.error_message}</Msg>
            )}
            {request.firmas.length > 0 && (
              <div className="stack" style={{ gap: 6 }}>
                <div className="field-label">Testigos</div>
                {request.firmas.map((f, i) => (
                  <div key={i} className="row row-wrap" style={{ gap: 8, fontSize: 12.8 }}>
                    {f.decision === 'firmada' ? <CheckCircle2 size={15} color="var(--mint-fg)" /> : <XCircle size={15} color="var(--red-fg)" />}
                    <strong>{f.username}</strong>
                    <span className="muted">{ROL_LABEL[f.rol as Rol] ?? f.rol}</span>
                    <span className="tiny muted">{f.decision === 'firmada' ? 'Firmó' : 'Rechazó'} {fmtDateTime(f.signed_at)}</span>
                    {f.reason && <span className="tiny muted">· {f.reason}</span>}
                  </div>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}

export function MySignRequestsPanel({
  active = true,
  onExecuted,
}: {
  active?: boolean;
  onExecuted: (exec: SignRequestExecution) => void;
}) {
  const { requests, loading, error, reload } = useMyRequests(active, 2500);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);

  const execute = async (id: number) => {
    setBusyId(id);
    setActionError(null);
    try {
      const exec = await api<SignRequestExecution>(`/api/authority/sign-requests/${id}/execute`, { method: 'POST', body: {} });
      onExecuted(exec);
      await reload();
    } catch (e) {
      setActionError((e as Error).message);
      await reload();
    } finally {
      setBusyId(null);
    }
  };

  const cancel = async (id: number) => {
    setBusyId(id);
    setActionError(null);
    try {
      await api(`/api/authority/sign-requests/${id}/cancel`, { method: 'POST', body: {} });
      await reload();
    } catch (e) {
      setActionError((e as Error).message);
    } finally {
      setBusyId(null);
    }
  };

  const openRequests = requests.filter((r) => r.status === 'pendiente' || r.status === 'firmada');
  const closedRequests = requests.filter((r) => !openRequests.includes(r));

  return (
    <div className="stack" style={{ gap: 10 }}>
      <div className="spread row-wrap">
        <div className="small muted">Solicitudes creadas por tu cuenta. Las firmas se recogen desde la sesión de cada testigo.</div>
        <button type="button" className="btn btn-secondary btn-sm" onClick={() => void reload()}>
          <RefreshCw size={14} /> Actualizar
        </button>
      </div>
      {error && <Msg kind="error">{error}</Msg>}
      {actionError && <Msg kind="error">{actionError}</Msg>}
      {loading && requests.length === 0 ? (
        <div className="loading-block"><Spinner /> Cargando solicitudes…</div>
      ) : requests.length === 0 ? (
        <EmptyState icon={<ShieldCheck size={26} />} title="Sin solicitudes" text="Cuando envíes un acto a firmas de testigos aparecerá aquí su estado." />
      ) : (
        <>
          {openRequests.map((r) => (
            <SignRequestRow key={r.id} req={r} busy={busyId === r.id} onExecute={() => void execute(r.id)} onCancel={() => void cancel(r.id)} />
          ))}
          {closedRequests.map((r) => (
            <SignRequestRow key={r.id} req={r} busy={false} />
          ))}
        </>
      )}
    </div>
  );
}

function SignRequestRow({
  req,
  busy,
  onExecute,
  onCancel,
}: {
  req: SignRequestSummary;
  busy: boolean;
  onExecute?: () => void;
  onCancel?: () => void;
}) {
  const firmas = req.firmas.filter((f) => f.decision === 'firmada');
  const badge = requestStatusBadge(req.status);
  return (
    <div className="request-card">
      <div className="spread row-wrap" style={{ alignItems: 'flex-start' }}>
        <div>
          <div className="row row-wrap" style={{ gap: 6 }}>
            <span className={cx('badge', badge.cls)}>{badge.label}</span>
            <span className="badge badge-gray">Solicitud #{req.id}</span>
            <span className="badge badge-lav">{requestKindLabel(req.kind)}</span>
          </div>
          <div className="small" style={{ marginTop: 6 }}><strong>{requestActionLabel(req.action)}</strong> · {requestTargetLabel(req)}</div>
          <div className="tiny muted" style={{ marginTop: 3 }}>
            Creada {fmtDateTime(req.created_at)} · vence {fmtDateTime(req.expires_at)} · firmas {firmas.length}/2
          </div>
          {req.motivo && <div className="small muted" style={{ marginTop: 4 }}>{req.motivo}</div>}
          {req.error_message && <div className="tiny" style={{ color: 'var(--red-fg)', marginTop: 4 }}>{req.error_message}</div>}
          {req.firmas.length > 0 && (
            <div className="row row-wrap" style={{ gap: 8, marginTop: 6 }}>
              {req.firmas.map((f, i) => (
                <span key={i} className="tiny muted">
                  {f.decision === 'firmada' ? '✔' : '✖'} {f.username} ({ROL_LABEL[f.rol as Rol] ?? f.rol}) · {fmtDateTime(f.signed_at)}
                </span>
              ))}
            </div>
          )}
        </div>
        <div className="row row-wrap">
          {req.status === 'firmada' && onExecute && (
            <button type="button" className="btn btn-primary btn-sm" onClick={onExecute} disabled={busy}>
              {busy ? <Spinner size={14} /> : <CheckCircle2 size={14} />} Ejecutar acto
            </button>
          )}
          {(req.status === 'pendiente' || req.status === 'firmada') && onCancel && (
            <button type="button" className="btn btn-secondary btn-sm" onClick={onCancel} disabled={busy}>Cancelar</button>
          )}
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Resultados de actos ejecutados
// ---------------------------------------------------------------------------

export function DirectorResultModal({
  open,
  result,
  onClose,
  closeLabel = 'Entendido',
}: {
  open: boolean;
  result: DirectorAssignmentResult | null;
  onClose: () => void;
  closeLabel?: string;
}) {
  return (
    <Modal
      open={open && !!result}
      onClose={onClose}
      title="Acto de dirección registrado"
      subtitle="Guarda la contraseña temporal ahora; no se volverá a mostrar."
      size="md"
      dismissible={false}
      footer={<button type="button" className="btn btn-primary" onClick={onClose}><CheckCircle2 size={16} /> {closeLabel}</button>}
    >
      {result && (
        <div className="stack" style={{ gap: 12 }}>
          <div className="callout callout-info">
            <ShieldCheck size={18} />
            <span>{result.message}</span>
          </div>
          <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
            <div className="small muted">Nuevo titular de la dirección</div>
            <div style={{ fontSize: 16, fontWeight: 700 }}>{result.director_nombre}</div>
            <div className="tiny muted">@{result.director_username} · acta #{result.act_id}</div>
            <div className="mt-2">
              <div className="field-label" style={{ marginBottom: 5 }}>Contraseña temporal de un solo uso</div>
              <CodeBox text={result.temporary_password} />
            </div>
            <div className="hint mt-1">Deberá cambiarla en su primer inicio de sesión. La sesión de la dirección anterior quedó cerrada.</div>
          </div>
          {result.inhabilitados.length > 0 && (
            <div className="small">
              <strong>Cuenta(s) inhabilitada(s):</strong>{' '}
              {result.inhabilitados.map((d) => `@${d.username}`).join(', ')}. Pueden restituirse después mediante un acto de autoridad.
            </div>
          )}
          <div className="small">
            <strong>Testigos firmantes:</strong>{' '}
            {result.testigos.map((t) => `${t.username} (${ROL_LABEL[t.rol as Rol] ?? t.rol})`).join(' · ')}
          </div>
          {result.evidence_sha256 && (
            <div className="tiny muted" style={{ wordBreak: 'break-all' }}>
              Evidencia adjunta · SHA-256: {result.evidence_sha256}
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}

export function AuthorityResultModal({
  open,
  result,
  onClose,
}: {
  open: boolean;
  result: AuthorityManagementResult | null;
  onClose: () => void;
}) {
  return (
    <Modal
      open={open && !!result}
      onClose={onClose}
      title="Acto de autoridad registrado"
      subtitle="El resultado queda asentado en el historial de actos y en la auditoría local."
      size="md"
      dismissible={false}
      footer={<button type="button" className="btn btn-primary" onClick={onClose}><CheckCircle2 size={16} /> Entendido, ya lo guardé</button>}
    >
      {result && (
        <div className="stack" style={{ gap: 12 }}>
          <div className="callout callout-info">
            <ShieldCheck size={18} />
            <span>{result.message}</span>
          </div>
          {result.activation_code && (
            <div className="card card-pad" style={{ background: 'var(--surface-2)' }}>
              <div className="row" style={{ gap: 8, marginBottom: 8 }}>
                <KeyRound size={17} />
                <strong>Código de activación · @{result.username}</strong>
              </div>
              <CodeBox text={result.activation_code} />
              <div className="row row-wrap mt-2">
                <CopyButton text={result.activation_code} label="Copiar código" />
              </div>
              <div className="hint mt-2">
                Este código no caduca por tiempo, es de un solo uso y solo se guarda como hash. Entrégalo impreso en sobre resellado; no se volverá a mostrar.
              </div>
            </div>
          )}
          <div className="small">
            <strong>Testigos firmantes:</strong>{' '}
            {result.testigos.map((t) => `${t.username} (${ROL_LABEL[t.rol as Rol] ?? t.rol})`).join(' · ')}
          </div>
          <div className="tiny muted">Acta #{result.act_id}</div>
          {result.evidence_sha256 && (
            <div className="tiny muted" style={{ wordBreak: 'break-all' }}>
              Evidencia adjunta · SHA-256: {result.evidence_sha256}
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}

export function StaffBadge({ rol }: { rol: Rol }) {
  const cls =
    rol === 'director' || rol === 'autoridad'
      ? 'badge-lav'
      : rol === 'subdirector'
        ? 'badge-blue'
        : rol === 'secretaria'
          ? 'badge-amber'
          : 'badge-green';
  return (
    <span className={cx('badge', cls)}>
      {rol === 'autoridad' && <ShieldCheck size={12} />}
      {rol === 'subdirector' && <UsersRound size={12} />}
      {ROL_LABEL[rol]}
    </span>
  );
}
