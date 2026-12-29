// SPDX-License-Identifier: GPL-3.0-or-later
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { AlertTriangle, Leaf, RefreshCw, ShieldAlert } from 'lucide-react';
import { AuthProvider, ToastProvider, useAuth } from './context';
import { applyTheme, getStoredTheme } from './theme';
import { Shell } from './components/Shell';
import { SetupWizard } from './pages/SetupWizard';
import { LoginPage } from './pages/LoginPage';
import { ForcePasswordChange } from './pages/ForcePasswordChange';
import { DashboardPage } from './pages/DashboardPage';
import { AttendancePage } from './pages/AttendancePage';
import { GradesPage } from './pages/GradesPage';
import { StudentsPage } from './pages/StudentsPage';
import { StudentDetailPage } from './pages/StudentDetailPage';
import { ClassroomsPage } from './pages/ClassroomsPage';
import { GroupAnalyticsPage } from './pages/GroupAnalyticsPage';
import { ReportsPage } from './pages/ReportsPage';
import { UsersPage } from './pages/UsersPage';
import { BackupsPage } from './pages/BackupsPage';
import { SettingsPage } from './pages/SettingsPage';
import { HelpPage } from './pages/HelpPage';
import { CycleClosePage } from './pages/CycleClosePage';
import { ArchivePage } from './pages/ArchivePage';
import { AuthorityConsole } from './pages/AuthorityConsole';
import { EmptyState, Spinner } from './components/ui';
import type { Rol } from './types';

function Splash() {
  return (
    <div className="auth-page" style={{ gridTemplateColumns: '1fr' }}>
      <div className="auth-main" style={{ flexDirection: 'column', gap: 16, background: 'var(--content-bg)' }}>
        <div className="brand-mark" style={{ width: 52, height: 52, borderRadius: 16 }}><Leaf size={26} /></div>
        <div className="row" style={{ color: 'var(--muted)' }}><Spinner /> Cargando AulaMX…</div>
      </div>
    </div>
  );
}

function NoAccess() {
  return (
    <div className="page">
      <div className="card card-pad">
        <EmptyState
          icon={<ShieldAlert size={26} />}
          title="Esta sección no está disponible para tu rol"
          text="Si necesitas acceso, solicítalo al director(a) del plantel. Las funciones académicas y de administración están separadas por rol."
        />
      </div>
    </div>
  );
}

function Allow({ roles, children }: { roles: Rol[]; children: React.ReactNode }) {
  const { session } = useAuth();
  if (!session || !roles.includes(session.user.rol)) return <NoAccess />;
  return <>{children}</>;
}

function AppRoutes() {
  const { health, healthLoading, session, sessionLoading, refreshHealth } = useAuth();
  if (healthLoading || sessionLoading) return <Splash />;
  if (!health) {
    return (
      <div className="auth-page" style={{ gridTemplateColumns: '1fr' }}>
        <div className="auth-main" style={{ background: 'var(--content-bg)' }}>
          <div className="auth-card">
            <div className="report-icon" style={{ background: 'var(--red-bg)', color: 'var(--red-fg)', width: 46, height: 46, marginBottom: 12 }}>
              <AlertTriangle size={22} />
            </div>
            <h2>No se pudo conectar con el servidor local</h2>
            <p className="lead">La interfaz está abierta, pero el servicio de AulaMX no respondió. Cierra y vuelve a abrir la aplicación; si persiste, revisa que el equipo anfitrión esté encendido y en la misma red.</p>
            <button type="button" className="btn btn-primary mt-3" onClick={() => void refreshHealth()}><RefreshCw size={16} /> Reintentar</button>
          </div>
        </div>
      </div>
    );
  }
  if (health.needs_setup) return <SetupWizard onDone={() => void refreshHealth()} />;
  if (!session) return <LoginPage />;
  if (session.user.must_change_password) return <ForcePasswordChange />;
  if (session.user.rol === 'autoridad') return <AuthorityConsole />;
  return (
    <Routes>
      <Route element={<Shell />}>
        <Route index element={<DashboardPage />} />
        <Route path="asistencia" element={<AttendancePage />} />
        <Route path="calificaciones" element={<Allow roles={['director', 'subdirector', 'docente']}><GradesPage /></Allow>} />
        <Route path="alumnos" element={<StudentsPage />} />
        <Route path="alumnos/:id" element={<StudentDetailPage />} />
        <Route path="grupos" element={<ClassroomsPage />} />
        <Route path="grupos/:id/analitica" element={<Allow roles={['director', 'subdirector', 'docente']}><GroupAnalyticsPage /></Allow>} />
        <Route path="reportes" element={<ReportsPage />} />
        <Route path="archivo" element={<Allow roles={['director', 'subdirector', 'docente']}><ArchivePage /></Allow>} />
        <Route path="cierre" element={<Allow roles={['director']}><CycleClosePage /></Allow>} />
        <Route path="usuarios" element={<Allow roles={['director']}><UsersPage /></Allow>} />
        <Route path="respaldos" element={<Allow roles={['director']}><BackupsPage /></Allow>} />
        <Route path="configuracion" element={<Allow roles={['director']}><SettingsPage /></Allow>} />
        <Route path="ayuda" element={<HelpPage />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}

export default function App() {
  applyTheme(getStoredTheme());
  return (
    <BrowserRouter>
      <ToastProvider>
        <AuthProvider>
          <AppRoutes />
        </AuthProvider>
      </ToastProvider>
    </BrowserRouter>
  );
}
