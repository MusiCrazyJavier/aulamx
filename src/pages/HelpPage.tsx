// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from 'react';
import {
  BookOpen,
  ChevronDown,
  ChevronRight,
  DatabaseBackup,
  FileText,
  GraduationCap,
  KeyRound,
  Lock,
  Network,
  Scale,
  ShieldCheck,
  UsersRound,
  WifiOff,
} from 'lucide-react';
import { useAuth } from '../context';
import { PageHead, cx } from '../components/ui';

const FAQ: { q: string; a: React.ReactNode }[] = [
  {
    q: '¿Cómo se evalúa en preescolar, primaria, secundaria y CAM?',
    a: (
      <>
        <p><strong>Preescolar (Fase 2):</strong> sin calificaciones numéricas. Se registran observaciones y sugerencias por campo formativo en cada uno de los tres periodos; la acreditación se obtiene por cursar el grado.</p>
        <p><strong>Primaria (Fases 3 a 5):</strong> cuatro campos formativos. En 1.º la escala es de 6 a 10 y se acredita por cursar el grado; de 2.º a 6.º la escala es de 5 a 10 y se acredita con promedio final mínimo de 6 en los campos. La boleta oficial siempre informa por campos; opcionalmente el plantel puede capturar por asignaturas y AulaMX calcula el promedio del campo.</p>
        <p><strong>Secundaria (Fase 6):</strong> escala de 5 a 10 por disciplina, con promedio final mínimo de 6. Hasta cuatro disciplinas no acreditadas permiten regularización; con cinco o más se repite el grado. Educación Socioemocional/Tutoría no se considera para acreditación.</p>
        <p><strong>CAM:</strong> evaluación cualitativa por campos formativos y/o talleres, con Propuesta Curricular Adaptada (PCA) individual. No hay retención por calificaciones; la asistencia se registra como referencia.</p>
      </>
    ),
  },
  {
    q: '¿Qué es la PCA y cómo se usa en AulaMX?',
    a: (
      <p>La Propuesta Curricular Adaptada es el conjunto de apoyos, ajustes razonables y metas individuales para un alumno de CAM. En el perfil del alumno, el docente o director captura diagnóstico o barreras, apoyos, ajustes y metas. Esa información aparece en el informe de evaluación CAM. La PCA se guarda por ciclo escolar y se conserva aunque el alumno cambie de grupo.</p>
    ),
  },
  {
    q: '¿Cómo se protegen los datos personales del alumnado?',
    a: (
      <>
        <p>La base de datos se cifra con SQLCipher. La llave se resguarda envuelta con la contraseña de cada usuario mediante Argon2id y XChaCha20-Poly1305. Sin una contraseña válida o la llave maestra de custodia, el archivo no se puede abrir.</p>
        <p>Las sesiones usan cookies <code>HttpOnly</code> y <code>SameSite=Strict</code>, caducan por inactividad y exigen un encabezado anti-CSRF; el servidor valida el origen y el host de cada petición. Los intentos fallidos se bloquean temporalmente y los archivos sensibles se guardan con permisos privados y escritura atómica.</p>
        <p>La base puede bloquearse automáticamente tras los minutos de inactividad configurados (15 por defecto) o con el botón <strong>Bloquear base ahora</strong>, disponible para docentes, subdirección y dirección. Al bloquearse se cierra SQLCipher y se borran las llaves de la memoria; al iniciar sesión como docente, subdirector(a) o director(a) se desbloquea automáticamente, ya sea en el equipo anfitrión o desde la red local. Secretaría y las cuentas de autoridad no pueden desbloquearla.</p>
        <p>Los permisos separan lo que puede hacer cada rol: docentes, subdirección y dirección acceden a lo académico según su ámbito; secretaría requiere activación formal del director, con vigencia, y no accede a calificaciones ni biometría. Las cuentas de autoridad escolar usan una consola aislada sin datos académicos ni llave de la base. Las acciones sensibles se registran en una bitácora de auditoría.</p>
        <p>Para datos biométricos se requiere consentimiento informado de la madre, padre o persona tutora. AulaMX guarda únicamente plantillas matemáticas (vectores) cifradas, no fotografías; al retirar el consentimiento o dar de baja al alumno, las plantillas se eliminan. La asistencia manual siempre está disponible.</p>
        <p><strong>Importante:</strong> esta información es técnica y de apoyo; la escuela debe elaborar su aviso de privacidad y atender la normativa aplicable de protección de datos personales (federal y de su entidad).</p>
      </>
    ),
  },
  {
    q: '¿Cómo funciona la llave maestra de 24 horas?',
    a: (
      <>
        <p>La app custodia se inicializa en un dispositivo separado (por ejemplo, una USB resguardada por el director) con <code>aulamx-custodian init</code>. Genera una clave X25519 que nunca sale de ese dispositivo. La app principal solo guarda la clave pública y un bloque de recuperación sellado.</p>
        <p>Para obtener la llave maestra, AulaMX genera un reto AMXQ2 autenticado con un código de integridad derivado de la llave de la instalación. La custodia verifica el reto y su vigencia, calcula una clave derivada del reto y del día UTC en curso, y devuelve la llave de la base cifrada con esa derivación (AMXR2). AulaMX descifra la llave y emite una autorización de 24 horas ligada a la sesión concreta del director; se revoca al cerrar sesión o cambiar la contraseña. El reto vence a los 10 minutos y no puede reutilizarse en otro equipo.</p>
        <p>En una <strong>restauración</strong> AulaMX aún no tiene la llave de la base: elige una clave de autorización de recuperación de al menos 10 caracteres, la escribe en AulaMX y teclea la misma en la app custodia al responder el reto. La custodia rechaza retos no autenticados, viejos o firmados con otra clave.</p>
        <p>La llave maestra se exige para <strong>restaurar respaldos</strong> (cuando la base está bloqueada o el respaldo es de otra instalación) y para <strong>extraer la base abierta</strong>. El uso diario de asistencia y calificaciones no requiere la llave maestra.</p>
      </>
    ),
  },
  {
    q: '¿Cómo respaldo y restauro la información?',
    a: (
      <>
        <p>Los respaldos <code>.aulamx</code> contienen una copia SQLCipher cifrada con una clave aleatoria, la clave envuelta por la llave de la base y el vault de la instalación. Se crean desde <strong>Respaldos</strong> o automáticamente cada día.</p>
        <p>Para restaurar en el equipo anfitrión: entra a <strong>Respaldos → Restaurar</strong> o, si la base está bloqueada, usa <strong>Restaurar un respaldo</strong> en la pantalla de inicio de sesión. Si el respaldo tiene custodia, AulaMX pedirá una clave de autorización de recuperación (mínimo 10 caracteres): escríbela en AulaMX, genera el reto y teclea la misma clave en la app custodia al responderlo. Antes de reemplazar la base actual se crea un respaldo previo. La exportación abierta de la base omite las plantillas biométricas.</p>
        <p>Guarda copias en una USB o NAS local, separadas del equipo anfitrión. AulaMX no envía nada a la nube ni a internet.</p>
      </>
    ),
  },
  {
    q: '¿Cómo acceden otros equipos de la escuela por la red local?',
    a: (
      <>
        <p>El equipo anfitrión publica AulaMX en la red local mediante HTTPS con un certificado propio. En <strong>Respaldos</strong> encontrarás la dirección LAN (por ejemplo <code>https://192.168.1.32:47822</code>), la huella del certificado y el archivo <code>aulamx-ca.pem</code>.</p>
        <p>Para evitar avisos de seguridad, instala <code>aulamx-ca.pem</code> como autoridad de confianza en cada dispositivo cliente y abre la dirección LAN. La base se desbloquea automáticamente con el primer inicio de sesión de un docente, subdirector(a) o director(a), ya sea en el anfitrión o desde cualquier equipo de la red local. Usa una red Wi-Fi con contraseña y no compartas la red con invitados.</p>
      </>
    ),
  },
  {
    q: '¿Qué hace cada rol?',
    a: (
      <>
        <p><strong>Director(a):</strong> administrador del plantel y único titular activo de la dirección. Da de alta grupos y usuarios, asigna docentes, consulta todo el plantel, autoriza bajas lógicas, configura el sistema, gestiona respaldos y custodia, y consulta la bitácora. Puede entregar voluntariamente la dirección con dos testigos; para asignar, restituir o gestionar autoridades se usa la consola de autoridad escolar.</p>
        <p><strong>Subdirector(a):</strong> apoyo académico y único subdirector activo. Ve y gestiona lo académico del plantel, puede bloquear la base y desbloquearla al iniciar sesión, y firmar como testigo de actos de autoridad; no administra usuarios, respaldos, configuración, cierre de ciclo ni exportación. Un subdirector(a) activo también puede ser promovido a director(a).</p>
        <p><strong>Docente:</strong> ve solo sus grupos. Inscribe y edita alumnos de sus grupos, toma asistencia, captura calificaciones y observaciones, inscribe rostros con consentimiento, consulta analítica y genera reportes de sus grupos. No puede dar de baja alumnos.</p>
        <p><strong>Secretaría:</strong> cuenta inactiva por defecto. El director la activa con vigencia. Puede consultar grupos y alumnos, inscribir alumnos, generar reportes de asistencia y firmar como testigo si está activa y vigente; no desbloquea la base ni accede a calificaciones, analítica, reconocimiento facial, respaldos o configuración.</p>
        <p><strong>Autoridad escolar:</strong> 1 a 3 cuentas creadas en el levantamiento inicial (o la primera cuenta en una instalación existente). Se activan con un código de un solo uso sin caducidad, usan contraseña convencional sin caducidad y operan una consola aislada sin acceso académico ni llave de la base.</p>
      </>
    ),
  },
  {
    q: '¿Cómo funcionan las cuentas de autoridad escolar y la dirección única?',
    a: (
      <>
        <p>En el levantamiento inicial se registran de 1 a 3 cuentas de autoridad con nombre, cargo y usuario. Cada una recibe un <strong>código de activación de un solo uso, sin caducidad por tiempo</strong>, que solo se guarda como hash. La autoridad activa su contraseña desde su equipo en la red local cuando la base ya está desbloqueada; su cuenta no tiene llave de la base, no puede desbloquearla y no entra al portal académico.</p>
        <p>La consola de autoridad permite asignar, restituir o promover director(a) —incluido un subdirector(a) activo—, así como crear, cesar, reactivar o regenerar el código de otras autoridades. Todo acto exige <strong>dos testigos activos distintos</strong> (docente, secretaría o subdirección). El actor crea una <strong>solicitud de acto</strong> y cada testigo recibe un <strong>aviso emergente en su propia ventana abierta</strong>; revisa el acto y la evidencia, y firma o rechaza escribiendo su contraseña en su propio dispositivo. La autoridad, la persona designada u otra autoridad no pueden ser testigos. Se puede adjuntar opcionalmente fotografía o escaneo del oficio, referencia y nota de resguardo; la app no valida la autenticidad documental. Cuando hay dos firmas, quien creó la solicitud ejecuta el acto.</p>
        <p>Solo existe un director(a) activo a la vez. Al asignar o restituir se inhabilita al anterior (que puede restituirse después); el director en funciones también puede entregar la dirección. El nuevo titular recibe contraseña temporal. Todo acto queda en el historial de la consola con sus testigos y evidencia, y puede emitirse una constancia imprimible o guardarse como PDF.</p>
        <p>Las contraseñas de autoridad no caducan por tiempo y no usan biometría ni aplicación de autenticación. Al activar su cuenta, la autoridad recibe <strong>cinco códigos de recuperación personales de un solo uso</strong> (solo se guardan como hash) para restablecer su contraseña sin depender de otra persona. Si se pierde un código de activación, otra autoridad lo regenera con dos testigos. Como rescate de emergencia, en el equipo anfitrión el director con dos testigos puede regenerar el código de una autoridad cuando hay cero o una autoridad activada; con dos o más, debe intervenir otra autoridad. Debe permanecer al menos una autoridad activa y no hay borrado físico de cuentas, solo cese y reactivación.</p>
      </>
    ),
  },
  {
    q: '¿Qué pasa si el director falta un día o se reinicia el equipo?',
    a: (
      <>
        <p>El director(a) no es necesario para la operación académica diaria: docentes y subdirección pueden iniciar sesión, pasar lista, capturar calificaciones y generar reportes. Solo las tareas exclusivas de dirección (cierre de ciclo, usuarios, respaldos, configuración) esperan a que haya director(a). Un subdirector(a) o la autoridad escolar pueden cubrir la dirección mediante un acto con dos testigos.</p>
        <p>El servicio de AulaMX se inicia automáticamente al encender el equipo y queda disponible en la red local, pero con la base cifrada y bloqueada. Cuando un docente, subdirector(a) o director(a) inicia sesión con su contraseña —en el equipo anfitrión o desde su propio navegador en la red local— la base se desbloquea al instante para todos. Secretaría y las cuentas de autoridad no pueden desbloquearla. Si nadie usa el sistema durante el tiempo de inactividad configurado (15 minutos por defecto) o alguien pulsa <strong>Bloquear base ahora</strong>, la base vuelve a bloquearse y se desbloquea con el siguiente inicio de sesión académico.</p>
        <p>La configuración inicial y la restauración de respaldos con la base bloqueada se realizan en el equipo anfitrión; el uso diario no requiere presencia física en él.</p>
      </>
    ),
  },
  {
    q: '¿Qué pasa si un docente enferma o falta? ¿Se puede cubrir su grupo sin mezclar?',
    a: (
      <>
        <p>Dirección o subdirección pueden crear una <strong>cobertura temporal</strong> del grupo en <strong>Grupos → Cobertura</strong>. Pueden cubrir otro docente, personal de dirección o un maestro de otro plantel (dado de alta como cuenta de docente, sin grupos oficiales).</p>
        <p>El grupo conserva a su docente oficial. Quien cubre ve el grupo en una sección separada de <strong>Coberturas temporales</strong> y los selectores lo etiquetan como cobertura; nunca se mezclan alumnos de sus grupos propios con los del grupo cubierto. Durante la vigencia puede consultar y capturar asistencia, calificaciones, observaciones, PCA y reportes. Los datos quedan en el expediente de los alumnos del grupo y la trazabilidad registra la cuenta que capturó.</p>
        <p>Al terminar la fecha o al finalizar la cobertura, el sustituto pierde el acceso y el docente oficial conserva todo lo capturado. Si se requiere, mientras la cobertura esté activa dirección puede pulsar <strong>Hacer permanente</strong> para cambiar al docente oficial del grupo por el sustituto; el cambio queda auditado. No comparta la cuenta del docente ausente.</p>
      </>
    ),
  },
  {
    q: '¿Qué pasa si un docente olvida su contraseña o se va del plantel?',
    a: (
      <p>El director puede restablecer la contraseña de cualquier usuario desde <strong>Usuarios</strong>. Se genera una contraseña temporal nueva que se muestra una sola vez y debe cambiarse al ingresar; las sesiones abiertas de esa cuenta se cierran. Si un docente deja de laborar, el director debe reasignar sus grupos y desactivar la cuenta. Si se desactiva o cambia de rol a un docente, sus grupos quedan sin responsable hasta ser reasignados.</p>
    ),
  },
  {
    q: '¿Cómo cierro el ciclo escolar, reinscribo y qué pasa con los egresados?',
    a: (
      <>
        <p>El director entra a <strong>Cierre de ciclo</strong>. AulaMX muestra cada grupo activo y cada alumno con un destino sugerido: <strong>promover</strong> al siguiente grado o nivel, <strong>continuar/repetir</strong> en el mismo grado o <strong>egresar</strong>. En primaria y secundaria los grados terminales (3.º de preescolar, 6.º de primaria, 3.º de secundaria) egresan por defecto; en CAM se sugiere promoción cuando existe siguiente nivel (por ejemplo preescolar a primaria o secundaria a formación para el trabajo) y continuidad cuando no. El director puede ajustar cada alumno.</p>
        <p>Al confirmar, se crea un respaldo <code>previo_cierre</code>, se generan las aulas e inscripciones del ciclo nuevo y se archivan los egresados en un archivo cifrado independiente <code>.aulamxarch</code>; después se eliminan de la base activa (con <code>secure_delete</code> y compactación). Los alumnos que continúan conservan su expediente y su historial. Las aulas del ciclo anterior quedan inactivas.</p>
        <p>Los expedientes archivados se consultan en <strong>Archivo escolar</strong> (director y docentes). La base activa solo guarda el registro del archivo y su llave envuelta; el archivo se descifra y abre en modo solo lectura únicamente cuando se consulta un alumno y se cierra al terminar. El archivo también se copia a <code>respaldos/archives/</code>; si mueves los respaldos a otro equipo, lleva esa carpeta junto con los <code>.aulamx</code>.</p>
      </>
    ),
  },
];

export function HelpPage() {
  const { session } = useAuth();
  const [open, setOpen] = useState<number | null>(0);
  return (
    <div className="page">
      <PageHead
        title="Ayuda, normativa y privacidad"
        subtitle="Guía breve de uso y referencia del marco normativo de la SEP que da sustento al modelo académico de AulaMX."
      />

      <div className="callout callout-info mb-2">
        <WifiOff size={18} />
        <div>
          <strong>AulaMX funciona sin conexión a internet.</strong> Toda la información, los modelos de reconocimiento facial y los reportes se procesan en el equipo anfitrión y en la red local de la escuela. La documentación normativa descargada se guarda en la carpeta <code>docs/sep</code> de la instalación.
        </div>
      </div>

      <div className="help-grid mb-2">
        <div className="card help-card">
          <h2><Scale size={18} /> Marco normativo SEP</h2>
          <ul>
            <li><strong>Plan de Estudio 2022</strong> (Acuerdo 14/08/22 y su modificación 06/08/23): organización en fases 1 a 6 y cuatro campos formativos: Lenguajes; Saberes y Pensamiento Científico; Ética, Naturaleza y Sociedades; De lo Humano y lo Comunitario.</li>
            <li><strong>Acuerdo 10/09/23</strong> (DOF 27/09/2023, vigente): normas generales de evaluación, acreditación, promoción, regularización y certificación. Define tres periodos de evaluación y las escalas por nivel y grado.</li>
            <li><strong>Formatos de boleta DGAIR 2025–2026</strong>: referencia para la estructura de los reportes de AulaMX (preescolar, primaria y secundaria; con firma autógrafa o electrónica).</li>
            <li><strong>Educación especial y CAM</strong>: Orientaciones generales para el funcionamiento de los servicios de educación especial y Guía curricular CAM; PCA, apoyos y ajustes razonables.</li>
            <li><strong>Calendario escolar 2026–2027</strong> (Acuerdo 07/07/26): ciclo del 31 de agosto de 2026 al 9 de julio de 2027; las fechas son configurables para su escuela y entidad.</li>
          </ul>
        </div>
        <div className="card help-card">
          <h2><GraduationCap size={18} /> Evaluación en AulaMX</h2>
          <ul>
            <li><strong>Preescolar:</strong> cualitativa por campos, con observaciones en los tres periodos.</li>
            <li><strong>Primaria:</strong> por campos formativos. 1.º de 6 a 10; 2.º a 6.º de 5 a 10. El plantel puede optar por captura desglosada por asignaturas.</li>
            <li><strong>Secundaria:</strong> 5 a 10 por disciplina; los campos agrupan disciplinas. Educación Socioemocional/Tutoría no acredita.</li>
            <li><strong>CAM:</strong> cualitativa por campos y/o talleres, con PCA por alumno.</li>
            <li><strong>Tres periodos</strong> por ciclo, configurables en fechas y nombres.</li>
          </ul>
        </div>
        <div className="card help-card">
          <h2><Lock size={18} /> Privacidad y datos personales</h2>
          <ul>
            <li>Base cifrada con SQLCipher; contraseñas con Argon2id; sin servicios en la nube.</li>
            <li>Consentimiento informado para datos biométricos; solo plantillas cifradas, no fotografías.</li>
            <li>Baja lógica en lugar de borrado; bitácora de acciones sensibles.</li>
            <li>Acceso mínimo necesario por rol; secretaría sin acceso a calificaciones ni biometría.</li>
            <li>Elabore el aviso de privacidad del plantel y revise la normativa aplicable de su entidad.</li>
          </ul>
        </div>
        <div className="card help-card">
          <h2><UsersRound size={18} /> Flujo recomendado</h2>
          <ul>
            <li><strong>Director:</strong> configura el plantel, crea los grupos, asigna docentes y entrega credenciales temporales.</li>
            <li><strong>Docente:</strong> en su primer ingreso cambia su contraseña, revisa sus grupos y da de alta a los alumnos (con consentimiento biométrico si usará cámara).</li>
            <li><strong>Día a día:</strong> pase de lista (manual o con cámara) y captura de calificaciones/observaciones por periodo.</li>
            <li><strong>Cierre de periodo:</strong> revisa el tablero y la analítica, genera boletas y reportes, y guarda un respaldo.</li>
            <li><strong>Secretaría:</strong> el director activa la cuenta con vigencia cuando se requiera su apoyo formal.</li>
            <li><strong>Dirección y autoridad:</strong> la entrega, asignación o restitución del director(a) y los cambios de autoridades se firman con dos testigos en la consola correspondiente.</li>
          </ul>
        </div>
      </div>

      <div className="card card-pad mb-2">
        <div className="card-head">
          <div>
            <div className="card-title"><BookOpen size={17} style={{ verticalAlign: -3, marginRight: 5 }} />Preguntas frecuentes</div>
            <div className="card-sub">Toca una pregunta para ver la respuesta.</div>
          </div>
        </div>
        <div className="stack" style={{ gap: 8 }}>
          {FAQ.map((f, i) => (
            <div key={i} style={{ border: '1px solid var(--border)', borderRadius: 13, overflow: 'hidden', background: 'var(--surface-2)' }}>
              <button
                type="button"
                onClick={() => setOpen(open === i ? null : i)}
                style={{ width: '100%', display: 'flex', alignItems: 'center', gap: 9, padding: '12px 14px', background: 'transparent', border: 0, textAlign: 'left', fontWeight: 650, fontSize: 13.8 }}
                aria-expanded={open === i}
              >
                {open === i ? <ChevronDown size={17} /> : <ChevronRight size={17} />}
                <span style={{ flex: 1 }}>{f.q}</span>
              </button>
              {open === i && (
                <div className="small" style={{ padding: '2px 16px 15px 40px', color: 'var(--text-2)', lineHeight: 1.65, display: 'flex', flexDirection: 'column', gap: 7 }}>
                  {f.a}
                </div>
              )}
            </div>
          ))}
        </div>
      </div>

      <div className="grid grid-2">
        <div className="card help-card">
          <h2><FileText size={18} /> Documentación oficial descargada</h2>
          <p>Los siguientes documentos se descargaron de portales oficiales de la SEP, el DOF y el INAI, y se incluyen en <code>docs/sep/</code> con sus fuentes y huellas SHA-256 en <code>docs/sep/README.md</code>:</p>
          <ul>
            <li>Plan de Estudio 2022 (edición digital 2024).</li>
            <li>Acuerdo 10/09/23 sobre evaluación, acreditación, promoción y certificación.</li>
            <li>Programas sintéticos 2024 de las fases 1 a 6.</li>
            <li>Formatos de boletas de evaluación 2025–2026 (preescolar, primaria y secundaria; firma autógrafa y electrónica).</li>
            <li>Guía curricular CAM y Orientaciones generales para los servicios de educación especial.</li>
            <li>Acuerdo 07/07/26 del calendario escolar 2026–2027.</li>
            <li>Código de buenas prácticas del INAI para datos personales de niñas, niños y adolescentes.</li>
          </ul>
          <p className="mt-1">La documentación es de consulta; si su entidad emite formatos o calendarios propios, ajústelos en la configuración del plantel.</p>
        </div>
        <div className="card help-card">
          <h2><ShieldCheck size={18} /> Créditos, licencias y soporte técnico</h2>
          <p><strong>AulaMX</strong> versión {session?.version ?? '0.1.2'} · Aplicación de gestión escolar offline. Creada por <strong>JavierFR</strong> (@MusiCrazyJavier) y licenciada bajo <strong>GPL-3.0-or-later</strong>. Repositorio: <code>https://github.com/MusiCrazyJavier/aulamx</code></p>
          <p className="small muted">Herramienta independiente y no oficial: no cuenta con aval de la SEP ni de otra autoridad educativa y no utiliza escudos ni símbolos oficiales. El diseño tomó como referencia documentos normativos públicos de la SEP, el DOF y el INAI citados en <code>docs/sep</code>.</p>
          <ul>
            <li><strong>YuNet</strong> (detección de rostros): OpenCV Zoo, licencia MIT.</li>
            <li><strong>SFace</strong> (embeddings de 128 dimensiones): OpenCV Zoo, licencia Apache 2.0.</li>
            <li><strong>ONNX Runtime</strong> para inferencia local en CPU; modelos embebidos en la aplicación.</li>
            <li><strong>SQLCipher</strong> y <strong>SQLite</strong> para almacenamiento cifrado; <strong>Argon2id</strong>, <strong>X25519</strong> y <strong>XChaCha20-Poly1305</strong> para protección de llaves.</li>
            <li><strong>Impresión de PDF y hojas de cálculo</strong> generadas localmente por componentes Rust.</li>
          </ul>
          <p className="mt-1"><strong>Respaldo antes de actualizar:</strong> crea un respaldo manual y verifica que la app custodia esté disponible antes de instalar una nueva versión.</p>
        </div>
      </div>

      <div className="row row-wrap mt-3" style={{ gap: 8 }}>
        <span className="badge badge-gray"><DatabaseBackup size={12} /> Respaldos cifrados</span>
        <span className="badge badge-gray"><KeyRound size={12} /> Llave maestra 24 h</span>
        <span className="badge badge-gray"><Network size={12} /> Red local HTTPS</span>
        <span className="badge badge-gray"><WifiOff size={12} /> Sin internet</span>
        <span className="badge badge-gray"><ShieldCheck size={12} /> Auditoría</span>
      </div>
    </div>
  );
}
