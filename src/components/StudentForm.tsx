// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from 'react';
import { Save, ShieldCheck, UserPlus } from 'lucide-react';
import { api } from '../api';
import { useToast } from '../context';
import type { Student, StudentInput } from '../types';
import { Field, Modal, Msg, Spinner } from './ui';

const EMPTY: StudentInput = {
  nombres: '',
  apellidos: '',
  curp: null,
  fecha_nacimiento: null,
  sexo: null,
  tutor_nombre: '',
  tutor_telefono: '',
  tutor_email: '',
  direccion: '',
  notas: '',
  discapacidad: '',
  consentimiento_biometrico: false,
};

function fromStudent(s: Student): StudentInput {
  return {
    nombres: s.nombres,
    apellidos: s.apellidos,
    curp: s.curp,
    fecha_nacimiento: s.fecha_nacimiento,
    sexo: s.sexo,
    tutor_nombre: s.tutor_nombre,
    tutor_telefono: s.tutor_telefono,
    tutor_email: s.tutor_email,
    direccion: s.direccion,
    notas: s.notas,
    discapacidad: s.discapacidad,
    consentimiento_biometrico: s.consentimiento_biometrico,
  };
}

export function StudentFormModal({
  open,
  initial,
  classroomId,
  classroomName,
  esCam,
  esSecretaria,
  onClose,
  onSaved,
}: {
  open: boolean;
  initial: Student | null;
  classroomId: number;
  classroomName?: string;
  esCam: boolean;
  esSecretaria: boolean;
  onClose: () => void;
  onSaved: (s: Student) => void;
}) {
  const toast = useToast();
  const [form, setForm] = useState<StudentInput>(EMPTY);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    setForm(initial ? fromStudent(initial) : { ...EMPTY });
  }, [open, initial]);

  const patch = (p: Partial<StudentInput>) => setForm((f) => ({ ...f, ...p }));

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!form.nombres.trim() || !form.apellidos.trim()) {
      setError('Nombres y apellidos son obligatorios.');
      return;
    }
    if (form.curp && form.curp.trim() && form.curp.trim().length !== 18) {
      setError('La CURP debe tener 18 caracteres (déjala vacía si el alumno no la tiene).');
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const body = {
        ...form,
        curp: form.curp?.trim() ? form.curp.trim().toUpperCase() : null,
        fecha_nacimiento: form.fecha_nacimiento || null,
        sexo: form.sexo || null,
      };
      let saved: Student;
      if (initial) {
        saved = await api<Student>(`/api/students/${initial.id}`, { method: 'PUT', body });
        toast.success('Datos del alumno actualizados.');
      } else {
        saved = await api<Student>(`/api/classrooms/${classroomId}/students`, { method: 'POST', body });
        toast.success('Alumno inscrito correctamente.');
      }
      onSaved(saved);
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
      title={initial ? 'Editar datos del alumno' : 'Inscribir alumno'}
      subtitle={initial ? `${initial.nombre_completo}${classroomName ? ` · ${classroomName}` : ''}` : classroomName ? `Se inscribirá en ${classroomName}` : 'Alta de alumno en el grupo seleccionado'}
      size="lg"
      dismissible={!busy}
      footer={
        <>
          <button type="button" className="btn btn-secondary" onClick={onClose} disabled={busy}>Cancelar</button>
          <button type="submit" form="student-form" className="btn btn-primary" disabled={busy}>
            {busy ? <Spinner size={15} /> : initial ? <Save size={16} /> : <UserPlus size={16} />}
            {initial ? 'Guardar cambios' : 'Inscribir alumno'}
          </button>
        </>
      }
    >
      <form id="student-form" className="stack" style={{ gap: 14 }} onSubmit={submit}>
        {error && <Msg kind="error">{error}</Msg>}
        {esSecretaria && !initial && (
          <div className="callout callout-info">
            <ShieldCheck size={18} />
            <span>Como secretaría puedes inscribir alumnos. La edición posterior de datos, calificaciones, asistencia y biometría corresponde al docente o al director.</span>
          </div>
        )}
        <h4 style={{ fontSize: 13.5, fontWeight: 700 }}>Datos personales</h4>
        <div className="form-grid">
          <Field label="Nombres *">
            <input className="input" value={form.nombres} onChange={(e) => patch({ nombres: e.target.value })} autoFocus maxLength={80} placeholder="Nombre(s)" />
          </Field>
          <Field label="Apellidos *">
            <input className="input" value={form.apellidos} onChange={(e) => patch({ apellidos: e.target.value })} maxLength={80} placeholder="Apellido paterno y materno" />
          </Field>
          <Field label="CURP" hint="18 caracteres. Puedes dejarla vacía y capturarla después.">
            <input className="input" value={form.curp ?? ''} onChange={(e) => patch({ curp: e.target.value.toUpperCase().replace(/\s/g, '') || null })} maxLength={18} placeholder="Ej. GAPA160510MDFRRN01" />
          </Field>
          <Field label="Fecha de nacimiento">
            <input className="input" type="date" max={new Date().toISOString().slice(0, 10)} value={form.fecha_nacimiento ?? ''} onChange={(e) => patch({ fecha_nacimiento: e.target.value || null })} />
          </Field>
          <Field label="Sexo">
            <select className="select" value={form.sexo ?? ''} onChange={(e) => patch({ sexo: e.target.value || null })}>
              <option value="">No especificado</option>
              <option value="F">Mujer</option>
              <option value="M">Hombre</option>
              <option value="X">No binario / otro</option>
            </select>
          </Field>
        </div>

        <h4 style={{ fontSize: 13.5, fontWeight: 700 }}>Madre, padre o persona tutora</h4>
        <div className="form-grid">
          <Field label="Nombre completo">
            <input className="input" value={form.tutor_nombre} onChange={(e) => patch({ tutor_nombre: e.target.value })} maxLength={140} />
          </Field>
          <Field label="Teléfono">
            <input className="input" value={form.tutor_telefono} onChange={(e) => patch({ tutor_telefono: e.target.value })} maxLength={40} inputMode="tel" />
          </Field>
          <Field label="Correo electrónico" className="span-2">
            <input className="input" type="email" value={form.tutor_email} onChange={(e) => patch({ tutor_email: e.target.value })} maxLength={140} />
          </Field>
          <Field label="Domicilio" className="span-2">
            <input className="input" value={form.direccion} onChange={(e) => patch({ direccion: e.target.value })} maxLength={300} />
          </Field>
        </div>

        <h4 style={{ fontSize: 13.5, fontWeight: 700 }}>{esCam ? 'Información de apoyo educativo' : 'Notas para el personal docente'}</h4>
        <div className="form-grid">
          <Field
            label={esCam ? 'Condición, diagnóstico o barreras para el aprendizaje' : 'Condición de salud o apoyo relevante (opcional)'}
            className="span-2"
            hint={esCam ? 'Se usa como referencia para la Propuesta Curricular Adaptada (PCA) y los apoyos. Evita etiquetas; describe necesidades y apoyos.' : 'Datos sensibles: registra solo lo necesario para la atención y protección del alumno.'}
          >
            <textarea className="textarea" value={form.discapacidad} onChange={(e) => patch({ discapacidad: e.target.value })} maxLength={1000} rows={2} />
          </Field>
          <Field label="Notas generales" className="span-2">
            <textarea className="textarea" value={form.notas} onChange={(e) => patch({ notas: e.target.value })} maxLength={2000} rows={2} placeholder="Observaciones de inscripción, ajustes de accesibilidad, alergias, etc." />
          </Field>
        </div>

        <div className="card card-pad" style={{ background: 'var(--surface-2)', padding: 14 }}>
          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={form.consentimiento_biometrico}
              onChange={(e) => patch({ consentimiento_biometrico: e.target.checked })}
            />
            <span>
              <strong>Consentimiento informado para el tratamiento de datos biométricos.</strong> La madre, padre o persona tutora autoriza el
              uso de la plantilla facial del alumno únicamente para el registro de asistencia en AulaMX. Se almacenan plantillas matemáticas
              cifradas, no fotografías; al retirar el consentimiento o causar baja, las plantillas se eliminan.
            </span>
          </label>
          {esCam && <div className="hint mt-1">Para alumnos de CAM, valora si el reconocimiento facial es pertinente y no genera estrés o barreras; la asistencia manual siempre está disponible.</div>}
        </div>
      </form>
    </Modal>
  );
}
