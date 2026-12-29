// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useMemo, useState } from 'react';
import { NavLink, Outlet, useLocation, useNavigate } from 'react-router-dom';
import {
  Archive,
  BookOpenCheck,
  CalendarRange,
  CircleHelp,
  ClipboardCheck,
  DatabaseBackup,
  FileBarChart2,
  Home,
  Leaf,
  LockKeyhole,
  LogOut,
  Menu,
  School,
  Settings,
  UserCog,
  UsersRound,
  X,
} from 'lucide-react';
import { useAuth } from '../context';
import { Avatar, ThemeSwitcher, cx } from './ui';
import { ROL_LABEL } from '../utils';
import { WitnessPopupHost } from './WitnessPopup';
import type { Rol } from '../types';

interface NavDef {
  to: string;
  label: string;
  icon: React.ReactNode;
  roles: Rol[];
  end?: boolean;
}

const NAV_GROUPS: { title: string; items: NavDef[] }[] = [
  {
    title: 'General',
    items: [
      { to: '/', label: 'Inicio', icon: <Home size={18} />, roles: ['director', 'subdirector', 'docente', 'secretaria'], end: true },
      { to: '/asistencia', label: 'Asistencia', icon: <ClipboardCheck size={18} />, roles: ['director', 'subdirector', 'docente'] },
      { to: '/calificaciones', label: 'Calificaciones', icon: <BookOpenCheck size={19} />, roles: ['director', 'subdirector', 'docente'] },
      { to: '/alumnos', label: 'Alumnos', icon: <UsersRound size={18} />, roles: ['director', 'subdirector', 'docente', 'secretaria'] },
      { to: '/grupos', label: 'Grupos', icon: <School size={18} />, roles: ['director', 'subdirector', 'docente', 'secretaria'] },
    ],
  },
  {
    title: 'Gestión escolar',
    items: [
      { to: '/reportes', label: 'Reportes', icon: <FileBarChart2 size={18} />, roles: ['director', 'subdirector', 'docente', 'secretaria'] },
      { to: '/archivo', label: 'Archivo escolar', icon: <Archive size={18} />, roles: ['director', 'subdirector', 'docente'] },
      { to: '/cierre', label: 'Cierre de ciclo', icon: <CalendarRange size={18} />, roles: ['director'] },
      { to: '/usuarios', label: 'Usuarios', icon: <UserCog size={18} />, roles: ['director'] },
      { to: '/respaldos', label: 'Respaldos', icon: <DatabaseBackup size={18} />, roles: ['director'] },
      { to: '/configuracion', label: 'Configuración', icon: <Settings size={18} />, roles: ['director'] },
    ],
  },
  {
    title: 'Apoyo',
    items: [{ to: '/ayuda', label: 'Ayuda y normativa', icon: <CircleHelp size={18} />, roles: ['director', 'subdirector', 'docente', 'secretaria'] }],
  },
];

export function Shell() {
  const { session, logout, lockBase } = useAuth();
  const [open, setOpen] = useState(false);
  const location = useLocation();
  const navigate = useNavigate();
  useEffect(() => {
    setOpen(false);
  }, [location.pathname]);
  const rol = session!.user.rol;
  const groups = useMemo(
    () =>
      NAV_GROUPS.map((g) => ({ ...g, items: g.items.filter((i) => i.roles.includes(rol)) })).filter((g) => g.items.length > 0),
    [rol],
  );
  const pageTitle = useMemo(() => {
    const path = location.pathname;
    if (path === '/') return 'Inicio';
    if (path.startsWith('/alumnos/')) return 'Perfil del alumno';
    if (path.startsWith('/alumnos')) return 'Alumnos';
    if (path.startsWith('/calificaciones')) return 'Calificaciones';
    if (path.startsWith('/asistencia')) return 'Asistencia';
    if (path.startsWith('/grupos/')) return 'Análisis del grupo';
    if (path.startsWith('/grupos')) return 'Grupos';
    if (path.startsWith('/reportes')) return 'Reportes';
    if (path.startsWith('/archivo')) return 'Archivo escolar';
    if (path.startsWith('/cierre')) return 'Cierre de ciclo';
    if (path.startsWith('/respaldos')) return 'Respaldos';
    if (path.startsWith('/usuarios')) return 'Usuarios';
    if (path.startsWith('/configuracion')) return 'Configuración';
    if (path.startsWith('/ayuda')) return 'Ayuda';
    return 'AulaMX';
  }, [location.pathname]);

  return (
    <div className="app-shell">
      <div className={cx('sidebar-backdrop', open && 'open')} onClick={() => setOpen(false)} />
      <aside className={cx('sidebar', open && 'open')} aria-label="Navegación principal">
        <div className="sidebar-header">
          <div className="brand-mark"><Leaf size={21} /></div>
          <div style={{ flex: 1 }}>
            <div className="brand-name">AulaMX</div>
            <div className="brand-sub">Gestión escolar offline</div>
          </div>
          <button type="button" className="sidebar-icon-btn" onClick={() => setOpen(false)} aria-label="Cerrar menú" style={{ display: 'none' }}>
            <X size={17} />
          </button>
        </div>
        <div className="sidebar-school">
          <strong>{session!.school.nombre}</strong>
          <span>CCT {session!.school.cct} · Ciclo {session!.school.ciclo_escolar}</span>
        </div>
        <nav className="nav">
          {groups.map((g) => (
            <div key={g.title}>
              <div className="nav-section">{g.title}</div>
              {g.items.map((item) => (
                <NavLink key={item.to} to={item.to} end={item.end} className={({ isActive }) => cx('nav-item', isActive && 'active')}>
                  {item.icon}
                  <span>{item.label}</span>
                </NavLink>
              ))}
            </div>
          ))}
        </nav>
        <div className="sidebar-footer">
          <div className="user-card">
            <Avatar name={session!.user.nombre} />
            <div className="who">
              <strong>{session!.user.nombre}</strong>
              <span>{ROL_LABEL[session!.user.rol]}{session!.user.username ? ` · @${session!.user.username}` : ''}</span>
            </div>
          </div>
          <div className="sidebar-actions">
            <ThemeSwitcher />
            {session!.es_anfitrion && (rol === 'director' || rol === 'subdirector' || rol === 'docente') && (
              <button
                type="button"
                className="sidebar-icon-btn"
                title="Bloquear base ahora"
                aria-label="Bloquear base ahora"
                onClick={() => {
                  void lockBase().then(() => navigate('/'));
                }}
              >
                <LockKeyhole size={17} />
              </button>
            )}
            <button
              type="button"
              className="sidebar-icon-btn"
              title="Cerrar sesión"
              aria-label="Cerrar sesión"
              onClick={() => {
                void logout().then(() => navigate('/'));
              }}
            >
              <LogOut size={17} />
            </button>
            <div style={{ flex: 1 }} />
            <span className="tiny" style={{ color: 'var(--sidebar-muted)', alignSelf: 'center' }}>v{session!.version}</span>
          </div>
        </div>
      </aside>

      <div className="main">
        <header className="topbar-mobile">
          <button type="button" className="icon-btn" aria-label="Abrir menú" onClick={() => setOpen(true)}>
            <Menu size={20} />
          </button>
          <div className="row" style={{ gap: 8 }}>
            <div className="brand-mark" style={{ width: 32, height: 32, borderRadius: 10 }}><Leaf size={17} /></div>
            <div>
              <div className="brand-name" style={{ fontSize: 15 }}>{pageTitle}</div>
              <div className="brand-sub" style={{ color: 'var(--muted)' }}>{session!.school.nombre}</div>
            </div>
          </div>
          <Avatar name={session!.user.nombre} size="sm" />
        </header>
        <Outlet />
      </div>
      <WitnessPopupHost />
    </div>
  );
}
