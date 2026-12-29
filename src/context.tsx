// SPDX-License-Identifier: GPL-3.0-or-later
import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { api, onApiEvent } from './api';
import type { HealthInfo, SessionInfo } from './types';

// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------

type ToastKind = 'success' | 'error' | 'info';
interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}
interface ToastApi {
  push: (kind: ToastKind, message: string) => void;
  success: (message: string) => void;
  error: (message: string) => void;
  info: (message: string) => void;
}

const ToastCtx = createContext<ToastApi | null>(null);
export function useToast(): ToastApi {
  const ctx = useContext(ToastCtx);
  if (!ctx) throw new Error('useToast fuera de ToastProvider');
  return ctx;
}

export function ToastProvider({ children }: { children: React.ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const counter = useRef(0);
  const remove = useCallback((id: number) => setItems((xs) => xs.filter((x) => x.id !== id)), []);
  const push = useCallback(
    (kind: ToastKind, message: string) => {
      const id = ++counter.current;
      setItems((xs) => [...xs.slice(-4), { id, kind, message }]);
      window.setTimeout(() => remove(id), kind === 'error' ? 8000 : 5000);
    },
    [remove],
  );
  const value = useMemo<ToastApi>(
    () => ({
      push,
      success: (m) => push('success', m),
      error: (m) => push('error', m),
      info: (m) => push('info', m),
    }),
    [push],
  );
  return (
    <ToastCtx.Provider value={value}>
      {children}
      <div className="toast-stack" aria-live="polite" aria-atomic="true">
        {items.map((t) => (
          <div key={t.id} className={`toast toast-${t.kind}`} role={t.kind === 'error' ? 'alert' : 'status'}>
            {t.kind === 'success' && <CheckCircle2 size={18} />}
            {t.kind === 'error' && <XCircle size={18} />}
            {t.kind === 'info' && <Info size={18} />}
            <span style={{ flex: 1 }}>{t.message}</span>
            <button type="button" aria-label="Cerrar aviso" onClick={() => remove(t.id)}>
              <X size={15} />
            </button>
          </div>
        ))}
      </div>
    </ToastCtx.Provider>
  );
}

// ---------------------------------------------------------------------------
// Sesión y salud del servidor
// ---------------------------------------------------------------------------

interface AuthApi {
  health: HealthInfo | null;
  healthLoading: boolean;
  session: SessionInfo | null;
  sessionLoading: boolean;
  refreshHealth: () => Promise<HealthInfo | null>;
  refreshSession: () => Promise<SessionInfo | null>;
  login: (username: string, password: string) => Promise<SessionInfo>;
  logout: () => Promise<void>;
  lockBase: () => Promise<void>;
  changePassword: (current: string, next: string) => Promise<SessionInfo>;
  setSession: (s: SessionInfo | null) => void;
}

const AuthCtx = createContext<AuthApi | null>(null);
export function useAuth(): AuthApi {
  const ctx = useContext(AuthCtx);
  if (!ctx) throw new Error('useAuth fuera de AuthProvider');
  return ctx;
}

export function AuthProvider({ children }: { children: React.ReactNode }) {
  const [health, setHealth] = useState<HealthInfo | null>(null);
  const [healthLoading, setHealthLoading] = useState(true);
  const [session, setSession] = useState<SessionInfo | null>(null);
  const [sessionLoading, setSessionLoading] = useState(true);
  const { info } = useToast();

  const refreshHealth = useCallback(async () => {
    try {
      const h = await api<HealthInfo>('/api/health', { silent401: true });
      setHealth(h);
      return h;
    } catch {
      setHealth(null);
      return null;
    } finally {
      setHealthLoading(false);
    }
  }, []);

  const refreshSession = useCallback(async () => {
    try {
      const s = await api<SessionInfo>('/api/auth/me', { silent401: true });
      setSession(s);
      return s;
    } catch {
      setSession(null);
      return null;
    } finally {
      setSessionLoading(false);
    }
  }, []);

  useEffect(() => {
    (async () => {
      const h = await refreshHealth();
      if (h && !h.needs_setup) {
        await refreshSession();
      } else {
        setSessionLoading(false);
      }
    })();
  }, [refreshHealth, refreshSession]);

  useEffect(() => {
    return onApiEvent((ev) => {
      if (ev.status === 401 && ev.code !== 'master_invalid') {
        setSession(null);
      }
      if (ev.status === 423) {
        setSession(null);
        void refreshHealth();
      }
    });
  }, [refreshHealth]);

  const login = useCallback(
    async (username: string, password: string) => {
      await api('/api/auth/login', { method: 'POST', body: { username, password }, silent401: true });
      const s = await api<SessionInfo>('/api/auth/me');
      setSession(s);
      setHealth((h) => (h ? { ...h, locked: false } : h));
      return s;
    },
    [],
  );

  const logout = useCallback(async () => {
    try {
      await api('/api/auth/logout', { method: 'POST', body: {}, silent401: true });
    } catch {
      // la sesión local se limpia de todos modos
    }
    setSession(null);
    info('Sesión cerrada.');
  }, [info]);

  const lockBase = useCallback(async () => {
    try {
      await api('/api/auth/lock', { method: 'POST', body: {} });
      info('Base bloqueada. Al iniciar sesión nuevamente como docente, subdirección o dirección se desbloqueará.');
    } catch (e) {
      info((e as Error).message);
    }
    setSession(null);
    await refreshHealth();
  }, [info, refreshHealth]);

  const changePassword = useCallback(async (current: string, next: string) => {
    const s = await api<SessionInfo>('/api/auth/change-password', {
      method: 'POST',
      body: { current_password: current, new_password: next },
    });
    setSession(s);
    return s;
  }, []);

  const value = useMemo<AuthApi>(
    () => ({ health, healthLoading, session, sessionLoading, refreshHealth, refreshSession, login, logout, lockBase, changePassword, setSession }),
    [health, healthLoading, session, sessionLoading, refreshHealth, refreshSession, login, logout, lockBase, changePassword],
  );

  return <AuthCtx.Provider value={value}>{children}</AuthCtx.Provider>;
}
