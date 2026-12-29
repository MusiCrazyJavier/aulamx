// SPDX-License-Identifier: GPL-3.0-or-later
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  AlertTriangle,
  Camera,
  CameraOff,
  Check,
  Copy,
  Inbox,
  Palette,
  Video,
  X,
} from 'lucide-react';
import { applyTheme, getStoredTheme, THEMES } from '../theme';
import { useToast } from '../context';
import { avatarColor, initials } from '../utils';
import type { Period } from '../types';

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(' ');
}

export function Spinner({ size = 18 }: { size?: number }) {
  return <span className="spinner" style={{ width: size, height: size }} aria-hidden="true" />;
}

export function LoadingBlock({ label = 'Cargando…' }: { label?: string }) {
  return (
    <div className="loading-block">
      <Spinner />
      <span>{label}</span>
    </div>
  );
}

export function EmptyState({
  icon,
  title,
  text,
  action,
}: {
  icon?: React.ReactNode;
  title: string;
  text?: string;
  action?: React.ReactNode;
}) {
  return (
    <div className="empty-state">
      <div className="ico">{icon ?? <Inbox size={26} />}</div>
      <h3>{title}</h3>
      {text && <p>{text}</p>}
      {action}
    </div>
  );
}

export function Avatar({ name, size = 'md' }: { name: string; size?: 'sm' | 'md' | 'lg' | 'xl' }) {
  const c = avatarColor(name);
  const cls = size === 'sm' ? 'avatar avatar-sm' : size === 'lg' ? 'avatar avatar-lg' : size === 'xl' ? 'avatar avatar-xl' : 'avatar';
  return (
    <span className={cls} style={{ background: c.bg, color: c.fg }} aria-hidden="true">
      {initials(name)}
    </span>
  );
}

// ---------------------------------------------------------------------------
// Modal
// ---------------------------------------------------------------------------

export function Modal({
  open,
  title,
  subtitle,
  onClose,
  size = 'md',
  children,
  footer,
  dismissible = true,
}: {
  open: boolean;
  title: string;
  subtitle?: string;
  onClose: () => void;
  size?: 'sm' | 'md' | 'lg' | 'xl';
  children: React.ReactNode;
  footer?: React.ReactNode;
  dismissible?: boolean;
}) {
  useEffect(() => {
    if (!open) return;
    const prev = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && dismissible) onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      document.body.style.overflow = prev;
      window.removeEventListener('keydown', onKey);
    };
  }, [open, onClose, dismissible]);

  if (!open) return null;
  return createPortal(
    <div
      className="modal-overlay"
      onMouseDown={(e) => {
        if (dismissible && e.target === e.currentTarget) onClose();
      }}
    >
      <div className={`modal modal-${size}`} role="dialog" aria-modal="true" aria-label={title}>
        <div className="modal-head">
          <div>
            <h3>{title}</h3>
            {subtitle && <p>{subtitle}</p>}
          </div>
          <button type="button" className="modal-close" onClick={onClose} aria-label="Cerrar" disabled={!dismissible}>
            <X size={17} />
          </button>
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>,
    document.body,
  );
}

export function ConfirmModal({
  open,
  title,
  children,
  confirmLabel = 'Confirmar',
  cancelLabel = 'Cancelar',
  danger = false,
  busy = false,
  onConfirm,
  onClose,
}: {
  open: boolean;
  title: string;
  children: React.ReactNode;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Modal
      open={open}
      title={title}
      onClose={onClose}
      size="sm"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>
            {cancelLabel}
          </button>
          <button type="button" className={cx('btn', danger ? 'btn-danger' : 'btn-primary')} onClick={onConfirm} disabled={busy}>
            {busy && <Spinner size={15} />}
            {confirmLabel}
          </button>
        </>
      }
    >
      <div className="stack" style={{ gap: 12 }}>
        {children}
      </div>
    </Modal>
  );
}

// ---------------------------------------------------------------------------
// Copiar
// ---------------------------------------------------------------------------

export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // intenta el método clásico
  }
  try {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(ta);
    return ok;
  } catch {
    return false;
  }
}

export function CopyButton({ text, label = 'Copiar', className = 'btn btn-secondary btn-sm' }: { text: string; label?: string; className?: string }) {
  const [copied, setCopied] = useState(false);
  const { info, error } = useToast();
  const onClick = async () => {
    const ok = await copyText(text);
    if (ok) {
      setCopied(true);
      info('Copiado al portapapeles.');
      window.setTimeout(() => setCopied(false), 1800);
    } else {
      error('No se pudo copiar automáticamente. Selecciona el texto y cópialo manualmente.');
    }
  };
  return (
    <button type="button" className={className} onClick={onClick}>
      {copied ? <Check size={14} /> : <Copy size={14} />}
      {copied ? 'Copiado' : label}
    </button>
  );
}

export function CodeBox({ text, label }: { text: string; label?: string }) {
  return (
    <div className="copy-row">
      <div className="code-box" aria-label={label}>
        {text}
      </div>
      <CopyButton text={text} />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Cámara
// ---------------------------------------------------------------------------

function cameraErrorMessage(e: unknown): string {
  const name = (e as { name?: string } | null)?.name ?? '';
  if (!window.isSecureContext) {
    return 'La cámara requiere un contexto seguro: usa http://127.0.0.1 en el equipo anfitrión o HTTPS en la red local (con el certificado de AulaMX confiado).';
  }
  if (name === 'NotAllowedError' || name === 'SecurityError') {
    return 'No se otorgó permiso para usar la cámara. Habilítalo en el navegador o en la configuración del sistema y vuelve a intentar.';
  }
  if (name === 'NotFoundError' || name === 'DevicesNotFoundError') {
    return 'No se encontró una cámara conectada. Conecta una webcam USB y vuelve a intentar.';
  }
  if (name === 'NotReadableError' || name === 'TrackStartError') {
    return 'La cámara está siendo usada por otra aplicación. Ciérrala y vuelve a intentar.';
  }
  return 'No se pudo iniciar la cámara. Verifica que esté conectada y con permiso.';
}

export function useCamera() {
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const [active, setActive] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const stop = useCallback(() => {
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((t) => t.stop());
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
    setActive(false);
  }, []);

  const start = useCallback(async () => {
    setError(null);
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
      setError('Este navegador o entorno no permite acceder a la cámara. Usa la asistencia manual o abre AulaMX en un navegador actualizado.');
      return false;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: 'user', width: { ideal: 1280 }, height: { ideal: 720 } },
        audio: false,
      });
      streamRef.current = stream;
      const v = videoRef.current;
      if (v) {
        v.srcObject = stream;
        v.muted = true;
        v.playsInline = true;
        await v.play().catch(() => undefined);
      }
      setActive(true);
      return true;
    } catch (e) {
      setError(cameraErrorMessage(e));
      stop();
      return false;
    }
  }, [stop]);

  const grabFrame = useCallback((maxSide = 960, quality = 0.84): string | null => {
    const v = videoRef.current;
    if (!v || !v.videoWidth || !v.videoHeight) return null;
    const scale = Math.min(1, maxSide / Math.max(v.videoWidth, v.videoHeight));
    const w = Math.round(v.videoWidth * scale);
    const h = Math.round(v.videoHeight * scale);
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;
    ctx.drawImage(v, 0, 0, w, h);
    return canvas.toDataURL('image/jpeg', quality);
  }, []);

  useEffect(() => () => stop(), [stop]);

  return { videoRef, active, error, start, stop, grabFrame };
}

export function CameraCapture({
  onCapture,
  busy = false,
  captureLabel = 'Capturar foto',
  overlay,
}: {
  onCapture: (dataUrl: string) => void | Promise<void>;
  busy?: boolean;
  captureLabel?: string;
  overlay?: React.ReactNode;
}) {
  const cam = useCamera();
  const [working, setWorking] = useState(false);
  const handleCapture = async () => {
    const frame = cam.grabFrame();
    if (!frame) return;
    setWorking(true);
    try {
      await onCapture(frame);
    } finally {
      setWorking(false);
    }
  };
  const disabled = busy || working;
  return (
    <div className="stack" style={{ gap: 10 }}>
      <div className="video-wrap">
        <video ref={cam.videoRef} autoPlay playsInline muted />
        {!cam.active && (
          <div className="video-placeholder">
            <CameraOff size={34} />
            <span>La cámara está apagada. Enciéndela para capturar el rostro.</span>
          </div>
        )}
        {cam.active && (
          <div className="video-meta">
            <span className="rec-dot" /> Cámara activa
          </div>
        )}
        {overlay}
      </div>
      {cam.error && (
        <div className="callout callout-warn">
          <AlertTriangle size={17} />
          <span>{cam.error}</span>
        </div>
      )}
      <div className="row row-wrap">
        {!cam.active ? (
          <button type="button" className="btn btn-secondary" onClick={() => cam.start()} disabled={disabled}>
            <Video size={16} /> Encender cámara
          </button>
        ) : (
          <>
            <button type="button" className="btn btn-primary" onClick={handleCapture} disabled={disabled}>
              {disabled ? <Spinner size={15} /> : <Camera size={16} />}
              {captureLabel}
            </button>
            <button type="button" className="btn btn-secondary" onClick={cam.stop} disabled={disabled}>
              <CameraOff size={16} /> Apagar
            </button>
          </>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Otros
// ---------------------------------------------------------------------------

export function ThemeSwitcher({ align = 'left', buttonClass = 'sidebar-icon-btn' }: { align?: 'left' | 'right'; buttonClass?: string }) {
  const [open, setOpen] = useState(false);
  const [theme, setTheme] = useState(getStoredTheme());
  const ref = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    applyTheme(theme);
  }, [theme]);
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', onDoc);
    return () => document.removeEventListener('mousedown', onDoc);
  }, [open]);
  return (
    <div className="theme-menu" ref={ref}>
      <button
        type="button"
        className={buttonClass}
        onClick={() => setOpen((v) => !v)}
        title="Cambiar tema visual"
        aria-label="Cambiar tema visual"
        aria-expanded={open}
      >
        <Palette size={17} />
      </button>
      {open && (
        <div className="theme-pop" style={align === 'right' ? { left: 'auto', right: 0, bottom: 'auto', top: 44 } : undefined}>
          <h4>Tema de la interfaz</h4>
          {THEMES.map((t) => (
            <button
              key={t.id}
              type="button"
              className={cx('theme-option', theme === t.id && 'active')}
              onClick={() => {
                setTheme(t.id);
                setOpen(false);
              }}
              title={t.hint}
            >
              <span className="theme-dot" style={{ background: t.dot }} />
              <span style={{ flex: 1 }}>{t.name}</span>
              {theme === t.id && <Check size={15} />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function PeriodTabs({ periods, value, onChange }: { periods: Period[]; value: number; onChange: (n: number) => void }) {
  return (
    <div className="segmented soft" role="tablist" aria-label="Periodo de evaluación">
      {periods.map((p) => (
        <button
          key={p.numero}
          type="button"
          role="tab"
          aria-selected={value === p.numero}
          className={cx('seg-btn', value === p.numero && 'active')}
          onClick={() => onChange(p.numero)}
          title={`${p.inicio} a ${p.fin}`}
        >
          {p.nombre}
        </button>
      ))}
    </div>
  );
}

export function Field({
  label,
  hint,
  className,
  children,
}: {
  label: string;
  hint?: string;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <div className={cx('field', className)}>
      <label>{label}</label>
      {children}
      {hint && <span className="hint">{hint}</span>}
    </div>
  );
}

export function PageHead({
  title,
  subtitle,
  actions,
  breadcrumb,
}: {
  title: string;
  subtitle?: React.ReactNode;
  actions?: React.ReactNode;
  breadcrumb?: React.ReactNode;
}) {
  return (
    <div className="page-head">
      <div>
        {breadcrumb && <div className="breadcrumb">{breadcrumb}</div>}
        <h1>{title}</h1>
        {subtitle && <div className="page-sub">{subtitle}</div>}
      </div>
      {actions && <div className="page-actions">{actions}</div>}
    </div>
  );
}

export function Msg({ kind, children }: { kind: 'error' | 'success' | 'info'; children: React.ReactNode }) {
  const cls = kind === 'error' ? 'error-text' : kind === 'success' ? 'success-text' : 'callout callout-info';
  return <div className={cls}>{children}</div>;
}
