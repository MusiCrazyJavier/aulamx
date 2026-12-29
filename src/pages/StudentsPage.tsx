// SPDX-License-Identifier: GPL-3.0-or-later
import { useCallback, useEffect, useMemo, useState } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import {
  Camera,
  CameraOff,
  Pencil,
  Plus,
  Search,
  ShieldAlert,
  UserMinus,
  UserPlus,
  UsersRound,
} from 'lucide-react';
import { api } from '../api';
import { useAuth, useToast } from '../context';
import type { Classroom, Student } from '../types';
import { Avatar, ConfirmModal, EmptyState, Field, LoadingBlock, Msg, PageHead, Spinner, cx } from '../components/ui';
import { StudentFormModal } from '../components/StudentForm';
import { classroomDisplayName, fmtDate } from '../utils';

export function StudentsPage() {
  const { session } = useAuth();
  const toast = useToast();
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const grupoParam = Number(searchParams.get('grupo'));
  const rol = session!.user.rol;
  const esCam = session!.school.tipo_plantel === 'cam';
  const puedeEditar = rol === 'director' || rol === 'subdirector' || rol === 'docente';
  const [classrooms, setClassrooms] = useState<Classroom[]>([]);
  const [classroomId, setClassroomId] = useState<number | null>(null);
  const [students, setStudents] = useState<Student[]>([]);
  const [includeInactive, setIncludeInactive] = useState(false);
  const [search, setSearch] = useState('');
  const [loadingList, setLoadingList] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<Student | null>(null);
  const [bajaTarget, setBajaTarget] = useState<Student | null>(null);
  const [bajaMotivo, setBajaMotivo] = useState('');
  const [bajaBusy, setBajaBusy] = useState(false);

  useEffect(() => {
    (async () => {
      try {
        const cs = await api<Classroom[]>('/api/classrooms');
        setClassrooms(cs);
        const fromParam = Number.isFinite(grupoParam) && grupoParam > 0 ? cs.find((c) => c.id === grupoParam) : undefined;
        const first = fromParam ?? cs.find((c) => c.activo) ?? cs[0];
        if (first) setClassroomId(first.id);
      } catch (e) {
        setError((e as Error).message);
      } finally {
        setLoadingList(false);
      }
    })();
  }, []);

  const load = useCallback(async (cid: number, inactive: boolean) => {
    setLoading(true);
    setError(null);
    try {
      setStudents(await api<Student[]>(`/api/classrooms/${cid}/students?include_inactive=${inactive ? 'true' : 'false'}`));
    } catch (e) {
      setError((e as Error).message);
      setStudents([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (classroomId !== null) void load(classroomId, includeInactive && puedeEditar);
  }, [classroomId, includeInactive, puedeEditar, load]);

  const selected = classrooms.find((c) => c.id === classroomId) ?? null;
  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return students;
    return students.filter((s) =>
      [s.nombre_completo, s.curp ?? '', s.tutor_nombre, s.tutor_telefono].some((v) => v.toLowerCase().includes(q)),
    );
  }, [students, search]);

  const openNew = () => {
    setEditing(null);
    setFormOpen(true);
  };
  const openEdit = (s: Student) => {
    setEditing(s);
    setFormOpen(true);
  };

  const doBaja = async () => {
    if (!bajaTarget) return;
    if (bajaMotivo.trim().length < 3) {
      toast.error('Escribe el motivo de la baja (mínimo 3 caracteres).');
      return;
    }
    setBajaBusy(true);
    try {
      await api<Student>(`/api/students/${bajaTarget.id}/baja`, { method: 'POST', body: { motivo: bajaMotivo.trim() } });
      toast.success('Alumno dado de baja. Su historial se conserva y sus plantillas faciales fueron eliminadas.');
      setBajaTarget(null);
      setBajaMotivo('');
      if (classroomId !== null) await load(classroomId, includeInactive && puedeEditar);
    } catch (e) {
      toast.error((e as Error).message);
    } finally {
      setBajaBusy(false);
    }
  };

  if (loadingList) {
    return <div className="page"><div className="card"><LoadingBlock label="Cargando grupos…" /></div></div>;
  }

  return (
    <div className="page">
      <PageHead
        title="Alumnos"
        subtitle={
          rol === 'secretaria'
            ? 'Consulta e inscripción de alumnos por grupo. La edición de datos, calificaciones y biometría corresponde al personal docente.'
            : 'Alta, edición y consulta de alumnos. Ningún alumno se borra físicamente: la baja es lógica, auditada y solo la realiza el director.'
        }
        actions={
          <>
            {selected && selected.activo && (
              <button type="button" className="btn btn-primary" onClick={openNew}>
                <UserPlus size={16} /> Agregar alumno
              </button>
            )}
          </>
        }
      />

      {classrooms.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<UsersRound size={27} />}
            title="Aún no hay grupos"
            text={['director', 'subdirector'].includes(rol) ? 'Crea los grupos del plantel y asígnales docente. Después podrás inscribir alumnos.' : 'El director aún no ha creado grupos o no tienes ninguno asignado.'}
            action={['director', 'subdirector'].includes(rol) ? <Link className="btn btn-primary" to="/grupos"><Plus size={16} /> Ir a Grupos</Link> : undefined}
          />
        </div>
      ) : (
        <>
          <div className="toolbar mb-2">
            <Field label="Grupo">
              <select className="select" value={classroomId ?? ''} onChange={(e) => setClassroomId(Number(e.target.value))}>
                {classrooms.map((c) => (
                  <option key={c.id} value={c.id}>{classroomDisplayName(c, session!.user.id)}{c.activo ? '' : ' (inactivo)'} · {c.students_count} alumno{c.students_count === 1 ? '' : 's'}</option>
                ))}
              </select>
            </Field>
            <Field label="Buscar" className="grow">
              <div style={{ position: 'relative' }}>
                <Search size={16} style={{ position: 'absolute', left: 11, top: '50%', transform: 'translateY(-50%)', color: 'var(--muted)' }} />
                <input className="input" style={{ paddingLeft: 34 }} placeholder="Nombre, CURP o tutor…" value={search} onChange={(e) => setSearch(e.target.value)} />
              </div>
            </Field>
            {puedeEditar && (
              <label className="checkbox-row" style={{ paddingBottom: 10 }}>
                <input type="checkbox" checked={includeInactive} onChange={(e) => setIncludeInactive(e.target.checked)} />
                <span>Mostrar bajas</span>
              </label>
            )}
          </div>

          {selected && !selected.activo && (
            <div className="callout callout-warn mb-2">
              <ShieldAlert size={18} />
              <span>Este grupo está inactivo. Puedes consultar su historial, pero no inscribir alumnos nuevos ni capturar asistencia o calificaciones.</span>
            </div>
          )}
          {selected && selected.capacidad > 0 && selected.activo && selected.students_count >= selected.capacidad && (
            <div className="callout callout-warn mb-2"><ShieldAlert size={18} /><span>El grupo alcanzó su capacidad configurada ({selected.capacidad}). Puedes inscribir más alumnos, pero conviene revisar la capacidad del aula.</span></div>
          )}
          {error && <div className="mb-2"><Msg kind="error">{error}</Msg></div>}

          {loading ? (
            <div className="card"><LoadingBlock label="Cargando alumnos…" /></div>
          ) : filtered.length === 0 ? (
            <div className="card">
              <EmptyState
                icon={<UsersRound size={27} />}
                title={students.length === 0 ? 'El grupo aún no tiene alumnos' : 'Sin resultados para la búsqueda'}
                text={students.length === 0 ? (rol === 'docente' ? 'Como docente responsable, da de alta a tus alumnos en cuanto tengas la lista del grupo.' : 'Inscribe a los alumnos del grupo para comenzar a tomar asistencia y capturar evaluaciones.') : 'Prueba con otro nombre, CURP o teléfono del tutor.'}
                action={students.length === 0 && selected?.activo ? <button type="button" className="btn btn-primary" onClick={openNew}><UserPlus size={16} /> Inscribir primer alumno</button> : undefined}
              />
            </div>
          ) : (
            <div className="student-card-grid">
              {filtered.map((s) => (
                <div className={cx('card student-card')} key={s.id} style={!s.activo ? { opacity: 0.72 } : undefined}>
                  <div className="student-top">
                    <Avatar name={s.nombre_completo} />
                    <div className="nm">
                      <strong title={s.nombre_completo}>{s.nombre_completo}</strong>
                      <span>{s.curp ?? 'Sin CURP registrada'}{s.fecha_nacimiento ? ` · ${fmtDate(s.fecha_nacimiento)}` : ''}</span>
                    </div>
                    <span className={cx('badge', s.activo ? 'badge-green' : 'badge-gray')}>{s.activo ? 'Activo' : 'Baja'}</span>
                  </div>
                  <div className="student-badges">
                    {!s.consentimiento_biometrico ? (
                      <span className="badge badge-gray"><CameraOff size={12} /> Sin consentimiento biométrico</span>
                    ) : s.face_count > 0 ? (
                      <span className="badge badge-teal"><Camera size={12} /> Rostro inscrito ({s.face_count})</span>
                    ) : (
                      <span className="badge badge-amber"><CameraOff size={12} /> Consentimiento sin rostro inscrito</span>
                    )}
                    {!s.activo && <span className="badge badge-gray">Baja lógica · historial conservado</span>}
                  </div>
                  <div className="student-info">
                    <span>Tutor: <b>{s.tutor_nombre || 'No registrado'}</b></span>
                    <span>Teléfono: <b>{s.tutor_telefono || '—'}</b></span>
                    <span>Inscripción: <b>{fmtDate(s.enrolled_at)}</b></span>
                    <span>Grupo: <b>{selected?.nombre ?? '—'}</b></span>
                  </div>
                  <div className="classroom-actions">
                    <button type="button" className="btn btn-soft btn-sm" onClick={() => navigate(`/alumnos/${s.id}`)}>Ver perfil</button>
                    {puedeEditar && s.activo && <button type="button" className="btn btn-secondary btn-sm" onClick={() => openEdit(s)}><Pencil size={14} /> Editar</button>}
                    {['director', 'subdirector'].includes(rol) && s.activo && (
                      <button type="button" className="btn btn-danger btn-sm" onClick={() => { setBajaTarget(s); setBajaMotivo(''); }}><UserMinus size={14} /> Baja</button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </>
      )}

      {selected && (
        <StudentFormModal
          open={formOpen}
          initial={editing}
          classroomId={selected.id}
          classroomName={selected.nombre}
          esCam={esCam}
          esSecretaria={rol === 'secretaria'}
          onClose={() => setFormOpen(false)}
          onSaved={() => {
            setFormOpen(false);
            if (classroomId !== null) void load(classroomId, includeInactive && puedeEditar);
          }}
        />
      )}

      <ConfirmModal
        open={!!bajaTarget}
        title="Dar de baja al alumno"
        confirmLabel="Confirmar baja"
        danger
        busy={bajaBusy}
        onClose={() => { if (!bajaBusy) setBajaTarget(null); }}
        onConfirm={() => void doBaja()}
      >
        <p>
          Vas a dar de baja a <strong>{bajaTarget?.nombre_completo}</strong>. La baja es <strong>lógica</strong>: el historial de asistencia y
          calificaciones se conserva para auditoría, el alumno deja de aparecer en los pases de lista y se eliminan sus plantillas faciales.
        </p>
        <Field label="Motivo de la baja *">
          <textarea className="textarea" value={bajaMotivo} onChange={(e) => setBajaMotivo(e.target.value)} placeholder="Ej. Cambio de escuela, trámite administrativo…" maxLength={300} rows={3} />
        </Field>
        <div className="hint">Solo el director puede dar de baja alumnos. La acción queda registrada en la bitácora.</div>
      </ConfirmModal>
    </div>
  );
}
