# Manual de usuario de AulaMX — dirección, subdirección, docencia, secretaría y autoridad escolar

**AulaMX** es el sistema de control escolar offline del plantel: asistencia, calificaciones, observaciones, reportes, respaldos, cierre de ciclo y actos de autoridad escolar, sin conexión a internet y sin depender de un servidor central.

> **Antes de empezar:** use solo la cuenta personal que le entregó la dirección o su autoridad. No comparta su contraseña ni deje la sesión abierta. Si es su primer ingreso con contraseña temporal, AulaMX le pedirá cambiarla; las autoridades activan su cuenta con un código de un solo uso.

---

## 1. Ingreso y seguridad de la sesión

1. Abra AulaMX en el equipo anfitrión o, desde otro equipo de la red local, entre a la dirección HTTPS que le indique la dirección del plantel (`https://…:47822`).
2. Escriba su usuario y contraseña y pulse **Entrar a AulaMX**.
3. Si es su primer ingreso, escriba la contraseña temporal y defina una nueva de al menos 10 caracteres, con letras y números. No use espacios al inicio o al final.

![Inicio de sesión](img/manual/u01-inicio-sesion.png)
*Figura 1. Pantalla de inicio de sesión. Si la base está bloqueada, un docente, subdirector(a) o director(a) puede desbloquearla al iniciar sesión, ya sea en el equipo anfitrión o desde la red local.*

### Bloqueo de la base

- AulaMX bloquea la base automáticamente después de **15 minutos sin uso** (el director puede ajustar el tiempo entre 5 y 240 minutos en Configuración).
- En el equipo anfitrión, un docente, subdirector(a) o el director también puede pulsar el botón de **candado** de la barra lateral (**Bloquear base ahora**) antes de retirarse.
- Al bloquearse, se cierran las sesiones y se pide iniciar sesión otra vez. **Secretaría y las cuentas de autoridad no pueden desbloquear la base**; solo docente, subdirector(a) o director(a) pueden desbloquearla con su contraseña al iniciar sesión, ya sea en el equipo anfitrión o desde su navegador en la red local.
- La sección **Activar cuenta de autoridad escolar** del inicio de sesión sirve para que una autoridad defina su contraseña con su código de un solo uso y reciba sus códigos personales de recuperación. Requiere que la base ya esté desbloqueada por una cuenta docente, de subdirección o de dirección. **Restablecer contraseña de autoridad** permite recuperar el acceso con uno de esos códigos de recuperación, sin depender de otra autoridad.
- Use el icono de **salir** (flecha) para cerrar su sesión al terminar, y el icono de **tema** para cambiar entre modo claro, oscuro y alto contraste.

### Si olvida su contraseña o la cuenta está bloqueada

- Si es personal del plantel, pida al director(a) que restablezca su contraseña desde **Usuarios**; si es autoridad escolar, use **Restablecer contraseña de autoridad** con uno de los códigos de recuperación que guardó al activar su cuenta. También otra autoridad puede generar un código nuevo con dos testigos. Recibirá una contraseña o códigos que deberá usar una sola vez.
- Tras 5 intentos fallidos la cuenta se bloquea temporalmente durante 5 minutos. Espere antes de reintentar.
- Una cuenta de secretaría solo funciona dentro de sus fechas de vigencia.
- Si es autoridad escolar y olvidó su contraseña, otra autoridad puede generar un nuevo código de activación con dos testigos; la dirección no administra cuentas de autoridad.

---

## 2. Roles y lo que puede hacer cada uno

| Función                                                   | Director(a)                                                                | Subdirector(a)                                               | Docente                                                   | Secretaría                                          | Autoridad escolar                  |
| --------------------------------------------------------- | -------------------------------------------------------------------------- | ------------------------------------------------------------ | --------------------------------------------------------- | --------------------------------------------------- | ---------------------------------- |
| Titular de la dirección                                   | Único activo                                                               | No                                                           | No                                                        | No                                                  | Asigna, restituye o recibe entrega |
| Ver tablero y analítica                                   | Todo el plantel                                                            | Todo el plantel                                              | Solo sus grupos                                           | No                                                  | No (consola aislada)               |
| Grupos y alumnos                                          | Crea/edita grupos, asigna docentes, consulta, inscribe, edita y da de baja | Igual que dirección en lo académico (grupos, alumnos, bajas) | Consulta/inscribe/edita alumnos de sus grupos activos     | Consulta grupos y alumnos activos, inscribe alumnos | No                                 |
| Asistencia y calificaciones                               | Sí                                                                         | Sí                                                           | Sí, solo sus grupos                                       | No (solo reportes de asistencia)                    | No                                 |
| PCA (CAM)                                                 | Sí                                                                         | Sí                                                           | Sí, sus grupos activos                                    | Consulta, no edita                                  | No                                 |
| Reconocimiento facial                                     | Sí (con consentimiento)                                                    | Sí (con consentimiento)                                      | Sí, alumnos de sus grupos activos                         | No                                                  | No                                 |
| Reportes                                                  | Boletas, concentrados, resumen y asistencia                                | Igual que dirección                                          | Boletas, concentrados, resumen y asistencia de sus grupos | Solo asistencia PDF/Excel                           | No                                 |
| Cierre de ciclo                                           | Sí                                                                         | No                                                           | No                                                        | No                                                  | No                                 |
| Archivo escolar                                           | Sí                                                                         | Sí (consulta)                                                | Sí (consulta)                                             | No                                                  | No                                 |
| Usuarios, respaldos, custodia, configuración, exportación | Sí                                                                         | No                                                           | No                                                        | No                                                  | No                                 |
| Desbloquear base al iniciar sesión / bloquear manual      | Sí                                                                         | Sí                                                           | Sí                                                        | No                                                  | No                                 |
| Firmar como testigo de un acto de autoridad               | No (es actor en la entrega)                                                | Sí                                                           | Sí                                                        | Sí (activa y vigente)                               | No                                 |
| Consola de autoridad: actos y cuentas de autoridad        | No (solo entrega voluntaria)                                               | No                                                           | No                                                        | No                                                  | Sí                                 |

**Reglas de autoridad y dirección:**

- Solo puede existir **un director(a) activo** a la vez. Al asignar o restituir se inhabilita al anterior, que puede restituirse después.
- Los actos de autoridad exigen **dos testigos activos distintos** entre sí, de la autoridad y de la persona designada. La autoridad o el director crea una **solicitud de acto**; los testigos reciben un **aviso emergente en su propia ventana abierta**, revisan el acto y la evidencia, y firman con su propia contraseña en su dispositivo (roles docente, secretaría o subdirección activos y con contraseña ya cambiada). Cuando hay dos firmas, quien creó la solicitud ejecuta el acto.
- Los cambios de cuentas de autoridad (alta, cese, reactivación o nuevo código) también requieren dos testigos con firma por sesión. Debe permanecer al menos una autoridad activa; las cuentas se inhabilitan, no se borran. Un subdirector(a) activo puede promoverse a director(a).
- Cada autoridad recibe **cinco códigos de recuperación personales de un solo uso** que permiten restablecer su contraseña sin depender de otra autoridad. Se muestran una sola vez y se guardan solo como hash; al usarlos se genera un lote nuevo.
- **Rescate local de emergencia**: si no hay ninguna autoridad activada o la única que hay no puede iniciar sesión, el director(a) en el equipo anfitrión puede solicitar con dos testigos un código nuevo para esa autoridad. Con dos o más autoridades activadas el rescate se bloquea y debe intervenir otra autoridad.
- La autoridad escolar no usa biometría ni aplicación de autenticación (TOTP). Su contraseña convencional no caduca por tiempo y su código de activación es de un solo uso y sin caducidad.

---

## 3. Director(a)

### 3.1 Tablero de inicio

Al entrar verá el panorama del plantel en el periodo seleccionado: tarjetas de acción, desempeño por grupo, alumnos que requieren acompañamiento, tendencia por campo, asistencia semanal, áreas de oportunidad y alertas.

![Panel del director](img/manual/u02-panel-director.png)
*Figura 2. Panel del director con el panorama del plantel. Puede cambiar entre Periodo 1, 2 y 3 en la parte superior derecha.*

- **Preparar**: grupos con docente y alumnos; abra **Grupos** para completar la organización.
- **Capturar**: porcentaje de calificaciones y pases de lista del periodo; use los accesos a **Calificaciones** y **Asistencia**.
- **Revisar**: alertas y alumnos a acompañar; pulse **Ver** para ir al tablero de alertas.
- **Entregar**: reportes generados en el periodo; abra **Reportes**.
- Las celdas de la matriz por grupo muestran promedios o porcentaje de logro y se colorean como fortaleza, en desarrollo o atención prioritaria. Haga clic en una celda para abrir la analítica del grupo.

### 3.2 Grupos

![Grupos](img/manual/u03-grupos.png)
*Figura 3. Grupos del ciclo escolar con docente asignado, alumnos inscritos y accesos a edición y analítica.*

- Pulse **Nuevo grupo** para crear un grupo (nombre, nivel, grado, docente, capacidad, talleres en CAM y modo de evaluación).
- Asigne un docente activo; si un docente se desactiva o cambia de rol, sus grupos quedan sin responsable.
- Desde cada grupo puede abrir **Alumnos**, **Analítica** o **Editar**. Un grupo con alumnos o calificaciones no permite cambiar nivel/grado/modo; cree un grupo nuevo si necesita otro esquema.
- Desactivar un grupo lo oculta de las operaciones pero conserva su historial.

### 3.2.1 Coberturas temporales (suplencias)

Si un docente enferma o falta, dirección o subdirección pueden asignar una **cobertura temporal** a otro docente, a personal de dirección o a un maestro de otro plantel sin cambiar al titular del grupo ni mezclar alumnos.

1. En **Grupos**, pulse **Cobertura** en la tarjeta del grupo.
2. Elija a la persona que cubrirá el grupo. Puede ser un docente activo, subdirección o dirección. Para un maestro de otro plantel, primero créelo en **Usuarios** con rol Docente (sin grupos oficiales) y entréguele su contraseña temporal para que la cambie.
3. Indique fecha de inicio, fecha de fin opcional (si se deja vacía, la cobertura dura hasta que dirección la finalice) y motivo opcional. No se permiten coberturas que se crucen en fechas.
4. Pulse **Asignar cobertura temporal**.

![Cobertura temporal creada](img/manual/c01b-cobertura-creada.png)
*Figura 4b. Coberturas temporales del grupo: el docente oficial no cambia. Dirección puede finalizar la cobertura o hacerla permanente mientras esté activa.*

- **Qué ve el sustituto**: en **Grupos** aparece una sección **Coberturas temporales** separada de **Mis grupos oficiales**. En Asistencia, Alumnos, Calificaciones y Reportes el grupo se etiqueta como “Cobertura temporal”; nunca se fusionan sus alumnos con los de sus propios grupos.
- **Qué puede hacer**: mientras la cobertura esté activa, consultar y capturar asistencia, calificaciones, observaciones, PCA, alumnos y reportes del grupo cubierto. No cambia la configuración del grupo.
- **Dónde quedan los logros**: en el expediente de los alumnos y del grupo. La auditoría y los campos de captura registran la cuenta del sustituto que los capturó; cuando el docente oficial regresa, ve todo lo registrado en su grupo.
- **Finalizar**: al terminar la fecha de fin el acceso se desactiva automáticamente; dirección/subdirección puede pulsar **Finalizar** antes de tiempo. El docente oficial conserva su acceso durante la cobertura.
- **Hacer permanente**: con la cobertura activa, dirección/subdirección puede pulsar **Hacer permanente** para cambiar al docente oficial del grupo por el sustituto. La cobertura queda “Convertida en permanente” y el docente anterior deja de ser titular del grupo (los expedientes de alumnos se conservan).

![Docente en cobertura temporal](img/manual/c02-docente-cobertura.png)
*Figura 4c. El docente sustituto ve el grupo cubierto en una sección aparte, con el titular oficial y la vigencia de la cobertura.*

![Cobertura convertida en permanente](img/manual/c04-cobertura-permanente.png)
*Figura 4d. Historial de coberturas: conversión a asignación permanente con trazabilidad del docente oficial anterior y del nuevo titular.*

### 3.3 Alumnos e inscripción

![Alumnos](img/manual/u04-alumnos.png)
*Figura 4. Lista de alumnos del grupo con búsqueda, alta, acceso al perfil, edición y baja (solo director).*

1. Elija el grupo en la parte superior.
2. Pulse **Agregar alumno** e inscríbalo con nombres, apellidos, CURP (opcional pero única), fecha de nacimiento, sexo, datos de tutor, domicilio, notas y condición/diagnóstico si aplica.
3. Marque el **consentimiento biométrico** solo si el padre, madre o tutor lo autorizó por escrito; sin él no se podrá inscribir el rostro.
4. Guarde. El alumno aparece en la lista y en el pase de lista del grupo.
5. Para una baja, pulse **Baja**, escriba el motivo (mínimo 3 caracteres) y confirme. La baja es **lógica**: conserva el expediente y elimina las plantillas faciales; deja de aparecer en listas y reportes activos. Solo el director(a) o el subdirector(a) pueden darla.
6. Para corregir datos, pulse **Editar**. Si retira el consentimiento biométrico, las plantillas faciales del alumno se eliminan.

### 3.4 Perfil del alumno

![Perfil del alumno](img/manual/u05-perfil-alumno.png)
*Figura 5. Perfil del alumno: desempeño, trayectoria por periodo, observaciones, datos de contacto, PCA y gestión de plantillas faciales.*

- Revise el desempeño por campo/disciplina, la trayectoria por periodo, las observaciones y los datos de contacto.
- En CAM, capture o ajuste la **Propuesta Curricular Adaptada (PCA)**: diagnóstico o barreras, apoyos, ajustes razonables y metas.
- Si el reconocimiento facial está activado en el plantel y el alumno tiene consentimiento, el docente, subdirector(a) o director puede inscribir hasta 3 plantillas desde la cámara. No se guardan fotografías, solo vectores matemáticos cifrados.
- Use **Eliminar plantillas** si se retira el consentimiento o por seguridad.

### 3.5 Asistencia

![Asistencia](img/manual/u07-asistencia.png)
*Figura 6. Pase de lista del grupo. Puede capturar manualmente o apoyarse con la cámara y siempre debe revisar antes de guardar.*

- Elija grupo y fecha (no puede ser futura).
- Para cada alumno seleccione **Presente**, **Ausente**, **Retardo** o **Justificado**; agregue una observación si lo necesita (máx. 300 caracteres).
- Botones rápidos como **Todos presentes** agilizan el pase; después guarde o **Guardar y cerrar** cuando no queden pendientes.
- La cámara está disponible para docentes/director con alumnos consentidos y plantilla inscrita. El sistema propone coincidencias; revise siempre y confirme. Si hay duda, use el pase manual.
- En el pase con cámara, el **marcado automático** exige dos lecturas consecutivas y un margen entre el mejor y el segundo alumno; las lecturas ambiguas se descartan para proteger al alumnado. Puede desactivar el marcado automático para revisar cada sugerencia.
- El historial de asistencia muestra los pases recientes del grupo.

### 3.6 Calificaciones y observaciones

![Calificaciones](img/manual/u06-calificaciones.png)
*Figura 7. Captura de calificaciones del grupo por periodo, con celdas por campo formativo o asignatura y acceso a observaciones.*

- Elija grupo y periodo (1, 2 o 3).
- En grupos numéricos capture calificaciones dentro de la escala (6–10 en 1.º de primaria; 5–10 en grados posteriores y secundaria).
- En preescolar y CAM utilice los niveles cualitativos: **Requiere apoyo**, **En proceso**, **Logrado** o **Destacado**.
- Pulse el botón de **Observaciones** en un alumno para registrar comentarios por rubro y periodo (máx. 2000 caracteres por observación). Las observaciones aparecen en boletas y reportes.
- Al terminar, pulse **Guardar cambios**. El sistema muestra un aviso de confirmación. Solo se capturan alumnos activos del grupo.

### 3.7 Reportes

![Reportes](img/manual/u08-reportes.png)
*Figura 8. Reportes disponibles para el grupo y periodo seleccionados, con historial de documentos generados.*

- Elija grupo, periodo y, para asistencia, el rango de fechas.
- Pulse **Generar boletas PDF**, **Generar concentrado XLSX**, **Generar resumen PDF**, **Generar asistencia PDF** o **Generar asistencia XLSX**.
- El archivo se descarga; en la app de escritorio se guarda automáticamente en `~/Descargas/AulaMX`. Si el navegador pregunta, elija una carpeta segura.
- Puede generar boletas de todo el grupo o de un solo alumno seleccionándolo en el campo correspondiente.
- Los reportes quedan en el historial y la bitácora. Los boletas incluyen los tres periodos; si faltan capturas, se muestran espacios pendientes.

### 3.8 Respaldos, restauración y llave maestra

![Respaldos](img/manual/u09-respaldos.png)
*Figura 9. Pantalla de Respaldos: custodia, red local, copias cifradas y llave maestra de 24 horas.*

- **Crear respaldo**: pulse **Crear respaldo** cuando lo necesite (además del respaldo automático diario configurado).
- **Copiar fuera del equipo**: guarde los archivos `.aulamx` en una USB o NAS local; si existen cierres de ciclo, copie también la carpeta `archives/` junto con los respaldos.
- **Restaurar**: pulse **Restaurar** en un respaldo, o **Restaurar un respaldo** en la pantalla de inicio si la base está bloqueada.
  - Si el respaldo tiene custodia, escriba una **clave de autorización de recuperación** (mínimo 10 caracteres, elija una fuerte), pulse para generar el reto `AMXQ2.P…` y cópielo.
  - En el otro dispositivo abra la app custodia, elija responder reto, pegue el reto y teclee **la misma clave**. Copie la respuesta `AMXR2…` y péguela en AulaMX.
  - Revise el resumen (plantel, ciclo, alumnos, grupos, usuarios) y aplique. Al aplicar se cierran todas las sesiones; entre con las credenciales del respaldo restaurado.
- **Llave maestra de 24 horas**: se requiere para exportar la base abierta (y en flujos con custodia). Pulse **Obtener llave maestra**, copie el reto `AMXQ2.D…`, respóndalo en la custodia y pegue la respuesta `AMXR2…`. La autorización vence en 24 h y queda ligada a esa sesión; si cierra sesión deberá generar otra.
- **Exportar base abierta (SQLite)**: solo en el equipo anfitrión con llave maestra vigente. Genera un archivo **sin cifrar** para auditoría o migración; **no incluye plantillas biométricas**, pero sí datos personales y académicos. Guárdelo en un medio cifrado y elimínelo al terminar. Requiere confirmar que entiende el riesgo.
- **Custodia**: en el asistente inicial o en esta pantalla puede inscribir el código `AMXE1…`, obtener el código de importación `AMXI1…` y consultar la huella de la custodia.

### 3.9 Usuarios

![Usuarios](img/manual/t10-usuarios.png)
*Figura 10. Gestión de usuarios: alta, roles (incluido subdirección), vigencia de secretaría, solicitudes de acto, entrega voluntaria de la dirección, preparación de testigos, restablecer contraseña y activar/desactivar. Las cuentas de autoridad no aparecen en esta lista.*

- **Nuevo usuario**: asigne usuario (3–32 caracteres, minúsculas/números/punto/guion), nombre, rol (docente, secretaría o subdirector(a)) y, para secretaría, vigencia opcional. AulaMX muestra la contraseña temporal una sola vez; entréguela en mano. La dirección no se crea ni se promueve desde este formulario.
- **Editar**: cambie nombre, rol o actividad. Para secretaría puede definir desde/hasta cuándo tendrá acceso. No puede quitarse a sí mismo el rol ni desactivar su propia cuenta, y solo puede existir un subdirector(a) activo.
- **Restablecer contraseña**: genera una contraseña temporal nueva y cierra las sesiones del usuario; se muestra una sola vez.
- **Titular anterior de la dirección**: aparece como cuenta inhabilitada y protegida. No se edita desde aquí; solo la autoridad escolar puede restituirla o reemplazarla mediante un acto con dos testigos.
- **Entregar dirección**: abre una solicitud de entrega voluntaria. Elija promover a un docente o subdirector(a) activo o crear una cuenta nueva de director(a), adjunte opcionalmente motivo, referencia del oficio, nota de resguardo y fotografía/escaneo. Al enviarla, los testigos con sesión abierta reciben un aviso emergente y firman desde su propia cuenta. Cuando hay dos firmas, pulse **Ejecutar acto** en la solicitud; el director(a) actual queda inhabilitado, el nuevo titular recibe una contraseña temporal y su sesión se cerrará al terminar. El acto queda en la consola de autoridad.
- **Solicitudes de acto**: botón del encabezado para consultar las solicitudes de entrega de dirección o rescate local creadas por la dirección, ver sus firmas y ejecutarlas o cancelarlas.
- **Preparación de testigos**: AulaMX muestra cuántas cuentas activas pueden testificar (docencia, secretaría y subdirección, con contraseña ya cambiada y vigentes). Se recomienda un pool de 3 cuentas activas: con 2 se puede crear un director externo, pero para promover o sustituir a una cuenta testigo se necesitan dos testigos distintos de ella.
- **Rescate local de autoridades**: si hay cero o una autoridad activada, desde el equipo anfitrión aparece la opción de solicitar un rescate con dos testigos (regenerar el código de una autoridad existente o, si no hay ninguna activada y hay cupo, crear una). Con dos o más autoridades activadas queda bloqueado.
- **Instalaciones anteriores a la Fase 1**: si aún no existe ninguna cuenta de autoridad, aparecerá un aviso para registrar la primera desde el equipo anfitrión con dos testigos. Después de ese primer alta, las autoridades se gestionan solo desde su consola aislada.
- Al desactivar o quitar rol de docente/director, sus grupos quedan sin responsable; reasígnelos en **Grupos**.

![Entrega voluntaria de la dirección](img/manual/a13-entrega-director-modal.png)
*Figura 10b. Modal de entrega voluntaria de la dirección desde Usuarios. Usted elige docente/subdirección o cuenta nueva y evidencia opcional; los testigos firman desde su propia sesión, no aquí.*

### 3.10 Cierre de ciclo y reinscripción

![Cierre de ciclo](img/manual/t11-cierre-ciclo.png)
*Figura 11. Asistente de cierre de ciclo con cada grupo, alumnos y destino sugerido.*

1. Vaya a **Cierre de ciclo**. Revise el ciclo actual y el ciclo nuevo sugerido (puede ajustar nombre, fechas y tres periodos; el ciclo nuevo debe ser el siguiente consecutivo).
2. Para cada alumno elija su destino:
   - **Promover**: pasa al siguiente grado o nivel y se le crea inscripción en un aula nueva.
   - **Continuar / repetir**: permanece en el mismo grado/nivel y se le reinscribe en el ciclo nuevo.
   - **Egresar y archivar**: su expediente se guarda en un archivo cifrado externo y se elimina de la base activa.
   - En escuelas regulares los grados terminales se sugieren como egreso; en CAM se sugiere promoción cuando existe siguiente nivel y continuidad cuando no. Puede aplicar un destino a todo el grupo y ajustar casos individuales.
3. Lea el resumen de promovidos, continuidad y egresados; marque la casilla de confirmación y pulse **Cerrar ciclo y generar reinscripción**. Confirme en el diálogo final.
4. AulaMX crea primero un respaldo `previo_cierre`, archiva a los egresados en un archivo `.aulamxarch` verificado y copiado a respaldos, genera las aulas e inscripciones del ciclo nuevo y desactiva las aulas anteriores. **Esta acción no se puede deshacer desde la aplicación**; para revertirla habría que restaurar el respaldo `previo_cierre`.
5. Después del cierre, revise **Grupos** (docentes asignados) y **Alumnos** (nuevos ingresos). Los egresados ya no aparecen en listas activas; consúltelos en **Archivo escolar**.

### 3.11 Archivo escolar

![Archivo escolar](img/manual/t12-archivo-escolar.png)
*Figura 12. Archivo escolar de ciclos cerrados. Seleccione un archivo y un alumno para ver su ficha de solo lectura.*

- Elija el archivo de un ciclo cerrado y busque por nombre, apellidos o CURP.
- Seleccione un alumno para ver sus datos, calificaciones por periodo, observaciones, asistencias, resumen y PCA.
- El archivo está cifrado fuera de la base activa y se abre bajo demanda en solo lectura; no se modifica ni se reimporta desde aquí.
- Si aparece “archivo físico no encontrado”, copie la carpeta `archives/` de los respaldos a la carpeta de archivos o a la de respaldos de este equipo.

### 3.12 Configuración y ayuda

![Configuración: evaluación y bienestar](img/manual/t06-config-evaluacion.png)
*Figura 13. Configuración: reconocimiento facial (umbral y margen) y bloqueo automático de la base.*

- **Plantel**: datos institucionales; tipo de plantel, ciclo y evaluación de primaria quedan fijos tras la instalación.
- **Ciclo y periodos**: fechas y nombres de los tres periodos.
- **Evaluación y bienestar**: umbral y margen facial, activar/desactivar reconocimiento facial, bloqueo automático de la base (0 desactiva; recomendado 15 min) y meta de asistencia.
- **Respaldos**: respaldo automático, retención (3–365 copias) y carpeta de respaldos (solo desde el equipo anfitrión).
- **Ayuda y normativa**: preguntas frecuentes, privacidad, llave maestra, respaldos, roles y referencias SEP.

![Ayuda integrada](img/manual/t13-ayuda.png)
*Figura 14. Ayuda integrada con explicación de privacidad, llave maestra, respaldos y roles.*

---

## 4. Docente

El docente ve únicamente sus grupos y la información de sus alumnos. No puede dar de baja ni modificar usuarios, respaldos o configuración.

### 4.1 Panel del docente

![Panel del docente](img/manual/d01-panel-docente.png)
*Figura 15. Panel del docente con sus grupos, capturas del periodo y alertas de acompañamiento.*

- Revise las tarjetas **Preparar**, **Capturar**, **Revisar** y **Entregar**.
- La matriz muestra solo sus grupos y, si tiene una cobertura temporal activa, también el grupo cubierto (se identifica en **Grupos → Coberturas temporales** y en los selectores).
- En **Grupos** los grupos oficiales y las coberturas temporales aparecen separados; las capturas en un grupo cubierto quedan registradas a su nombre en la trazabilidad y en el expediente de los alumnos del grupo, sin mezclarse con sus propios grupos.

### 4.2 Alumnos de sus grupos

![Alumnos del docente](img/manual/d04-alumnos-docente.png)
*Figura 16. Lista de alumnos del grupo del docente con búsqueda y acceso al perfil.*

- Elija el grupo, busque por nombre o CURP y abra **Ver perfil** para revisar desempeño, asistencia, PCA y estado biométrico.
- Puede inscribir alumnos en sus grupos activos y editar sus datos (incluido el consentimiento biométrico). La baja solo la realiza el director.
- En el perfil puede capturar la PCA en CAM, inscribir o eliminar plantillas faciales con consentimiento y revisar observaciones.

### 4.3 Asistencia

![Asistencia del docente](img/manual/d02-asistencia-docente.png)
*Figura 17. Pase de lista del grupo con captura manual o apoyo de cámara.*

- Tome el pase diario del grupo; guarde o cierre solo cuando no queden pendientes.
- La cámara reconoce solo alumnos activos del grupo con consentimiento y plantilla; las coincidencias son una ayuda y requieren revisión.
- Si la luz es baja, hay contraluz o el resultado es ambiguo, use el pase manual.

### 4.4 Calificaciones y observaciones

![Calificaciones del docente](img/manual/d03-calificaciones-docente.png)
*Figura 18. Captura de calificaciones del grupo del docente.*

- Capture por periodo según el tipo de grupo (numérico con escala oficial o cualitativo con niveles de logro).
- Agregue observaciones por rubro y periodo; revise y guarde.
- Puede consultar la analítica de sus grupos desde la matriz del panel o el botón de analítica del grupo.

### 4.5 Reportes del docente

![Reportes del docente](img/manual/d05-reportes-docente.png)
*Figura 19. Generación de boletas, concentrado, resumen y reportes de asistencia de los grupos del docente.*

- Genere boletas, concentrado XLSX, resumen del grupo y reportes de asistencia de sus grupos.
- El historial muestra solo los reportes generados por su cuenta.
- Entregue los archivos a las familias o a la dirección y elimine copias temporales de dispositivos compartidos.

---

## 5. Secretaría

La cuenta de secretaría nace inactiva. El director la activa con vigencia; puede consultar grupos y alumnos activos, inscribir alumnos y generar reportes de asistencia. **No** accede a calificaciones, analítica, PCA editable, reconocimiento facial, archivo escolar, respaldos, usuarios ni configuración.

### 5.1 Alumnos y grupos

![Alumnos de secretaría](img/manual/s01-alumnos-secretaria.png)
*Figura 20. Consulta e inscripción de alumnos desde secretaría.*

![Grupos de secretaría](img/manual/s02-grupos-secretaria.png)
*Figura 21. Consulta de grupos del ciclo vigente desde secretaría.*

- En **Alumnos** seleccione un grupo, busque y consulte la lista de alumnos activos. Puede inscribir alumnos nuevos en grupos activos del ciclo vigente.
- En **Grupos** consulte la lista de grupos y su docente; no puede crear ni editar grupos.

### 5.2 Reportes de asistencia

![Reportes de secretaría](img/manual/s03-reportes-secretaria.png)
*Figura 22. Secretaría solo genera reportes de asistencia del grupo y rango de fechas elegidos.*

- Elija grupo, fecha inicial y final (rango de asistencia).
- Pulse **Generar asistencia PDF** o **Generar asistencia XLSX**.
- Si el grupo no tiene alumnos activos, el botón se deshabilita y se muestra un aviso.
- No aparecen boletas ni concentrados de calificaciones: esas funciones corresponden a docentes y dirección.

### 5.3 Ayuda y privacidad

![Ayuda para secretaría](img/manual/s04-ayuda-secretaria.png)
*Figura 23. Ayuda integrada disponible para todos los roles.*

- Consulte **Ayuda y normativa** para dudas sobre privacidad, roles, respaldos y llave maestra.
- No comparta datos de alumnos por canales externos ni envíe reportes por mensajería; entréguelos en el plantel o por medios autorizados.

---

## 5A. Subdirector(a)

El subdirector(a) es un rol de apoyo académico y de confianza para actos de autoridad. Solo puede existir un subdirector(a) activo; el director(a) lo crea o activa desde **Usuarios**.

![Panel de subdirección](img/manual/a15-subdirector-inicio.png)
*Figura 24. El subdirector(a) ve el panorama académico del plantel, pero no aparecen Usuarios, Respaldos, Configuración ni Cierre de ciclo en su navegación.*

- **Puede hacer**: consultar y gestionar grupos, alumnos (incluida baja lógica), asistencia, calificaciones, PCA, analítica, reportes y archivo escolar; inscribir o eliminar plantillas faciales con consentimiento; bloquear manualmente la base desde el equipo anfitrión, desbloquearla al iniciar sesión (en el anfitrión o en la red local); y firmar como testigo de actos de autoridad con su propia contraseña.
- **No puede hacer**: administrar usuarios, respaldos, custodia, configuración, cierre de ciclo, exportación abierta ni gestionar cuentas o actos de autoridad.
- Si el subdirector(a) intenta entrar a una sección administrativa por URL, verá la pantalla de acceso restringido y la API rechazará la operación.
- Un subdirector(a) activo también puede ser promovido a director(a) mediante un acto de autoridad con dos testigos, sin necesidad de crear una cuenta nueva de dirección.

---

## 5B. Autoridad escolar (consola aislada)

Las cuentas de autoridad escolar (supervisión, jefatura de sector o servicio con funciones de autoridad) se crean en el levantamiento inicial —de 1 a 3— con nombre, cargo y usuario. No forman parte del personal académico y **no tienen llave de la base ni acceso al portal general**.

### Activación de la cuenta

![Activar cuenta de autoridad](img/manual/a03-activar-autoridad.png)
*Figura 25. Activación desde el inicio de sesión con usuario, código de un solo uso y contraseña nueva. La base debe estar desbloqueada por docente, subdirección o dirección. Al activar se muestran además los códigos de recuperación personales.*

1. Pida a un docente, subdirector(a) o director(a) que inicie sesión para desbloquear la base (puede ser en el anfitrión o desde la red local).
2. En la pantalla de inicio de sesión pulse **Activar cuenta de autoridad escolar**.
3. Escriba su usuario, pegue el código `AMXA1.…` entregado en sobre resellado y defina una contraseña de al menos 10 caracteres con letras y números.
4. Al activar, el código queda invalidado y AulaMX muestra **cinco códigos de recuperación personales** (`AMXRC1.…`). Guárdelos ahora: se muestran una sola vez y solo se almacenan como hash. Luego inicie sesión normalmente con su usuario y contraseña.

![Códigos de recuperación de autoridad](img/manual/a17-codigos-recuperacion.png)
*Figura 25b. Códigos de recuperación personales de la autoridad: se muestran una sola vez y permiten restablecer la contraseña sin otra autoridad.*

### Recuperar la contraseña de autoridad

1. En el inicio de sesión pulse **Restablecer contraseña de autoridad**.
2. Escriba su usuario, uno de sus códigos de recuperación y defina una contraseña nueva.
3. AulaMX muestra un lote nuevo de cinco códigos de recuperación; los anteriores quedan invalidados. Inicie sesión con su nueva contraseña.
4. Si no conserva ningún código, pida a otra autoridad que genere un código nuevo con dos testigos, o use el rescate local de emergencia desde Usuarios si solo hay una autoridad activada.

![Restablecer contraseña de autoridad](img/manual/a18-recuperacion-autoridad.png)
*Figura 25c. Restablecimiento de contraseña de autoridad con un código de recuperación personal.*

- El código es de **un solo uso, no caduca por tiempo y solo se guarda como hash**; si se extravía, otra autoridad lo regenera con dos testigos.
- La contraseña de autoridad es convencional, **no caduca por tiempo** y puede cambiarse voluntariamente desde el botón **Cambiar contraseña** de la consola.
- La autoridad no desbloquea la base bloqueada, no puede usar el portal académico y no dispone de biometría ni TOTP.

### Consola de autoridad: Dirección

![Consola de autoridad](img/manual/a04-consola-autoridad.png)
*Figura 26. Consola aislada de autoridad: panorama de la dirección vigente, requisitos del acto y pestañas Dirección, Autoridades y Actos.*

- La pestaña **Dirección** muestra el director(a) vigente y el número de testigos activos disponibles. Si hay menos de dos testigos activos, no se puede firmar un acto hasta reactivar o crear cuentas de apoyo.
- Pulse **Asignar, restituir o promover director(a)** para abrir el acto. Puede promover a un docente activo, crear una cuenta nueva de director(a) o restituir a un director(a) inhabilitado.

![Asignar director(a)](img/manual/a08-asignar-director-modal.png)
*Figura 27. Solicitud de acto de dirección con motivo, referencia del oficio, nota de resguardo y evidencia fotográfica opcional. Los testigos ya no escriben su contraseña en este formulario.*

![Aviso emergente al testigo](img/manual/a16-popup-testigo.png)
*Figura 27b. Aviso emergente en la ventana abierta del testigo. Revisa el acto y la evidencia, y firma o rechaza con su propia contraseña en su propio dispositivo.*

![Solicitud con dos firmas lista para ejecutar](img/manual/a08b-solicitud-lista.png)
*Figura 27c. La autoridad ve llegar las dos firmas y ejecuta el acto. El resultado con contraseña temporal o código de activación se muestra una sola vez.*

- **Evidencia opcional**: puede adjuntar una fotografía o escaneo del oficio; AulaMX la reduce y la guarda cifrada dentro de la base local. La app **no valida la autenticidad** del documento. Los testigos ven la evidencia en su aviso antes de firmar; no se sincroniza a un servidor central ni se incluye en la exportación abierta.
- **Firma por sesión de testigos**: al pulsar **Enviar solicitud a testigos**, los testigos elegibles que tengan su sesión abierta en la escuela reciben un aviso emergente en su propia ventana. Cada testigo revisa el acto y la evidencia y pulsa **Firmar acto** escribiendo su contraseña en su propio dispositivo; también puede rechazar. No comparta contraseñas ni las capture en el equipo de la autoridad. La autoridad, la persona designada u otra autoridad no pueden firmar.
- **Dos firmas y ejecución**: la solicitud pasa por esperando firmas (0/2 → 1/2 → 2/2). Con dos firmas, quien creó la solicitud pulsa **Ejecutar acto**. Si cierra la ventana, la solicitud sigue disponible en la pestaña **Solicitudes** durante 24 horas. Si un testigo rechaza, la solicitud se cierra y debe crear una nueva.
- Al ejecutar, el director(a) anterior queda inhabilitado y el nuevo titular recibe una contraseña temporal que se muestra una sola vez y debe cambiarse en el primer ingreso. Un subdirector(a) activo también puede ser promovido.

![Resultado del acto de dirección](img/manual/a09-resultado-direccion.png)
*Figura 28. Resultado del acto: contraseña temporal de un solo uso, cuentas inhabilitadas, testigos firmantes y huella de la evidencia.*

- Si el director(a) en funciones entra a **Usuarios → Entregar dirección**, puede hacer una entrega voluntaria; el procedimiento es el mismo y el sistema cierra su sesión al terminar.

### Consola de autoridad: cuentas de autoridad

![Gestión de autoridades](img/manual/a07-autoridades.png)
*Figura 29. Cuentas de autoridad: máximo 3 activas, con cese, reactivación y regeneración de código. La propia cuenta no puede cesarse ni regenerar su código desde sí misma.*

![Nueva autoridad](img/manual/a05-nueva-autoridad-modal.png)
*Figura 30. Alta de una cuenta de autoridad con datos, evidencia opcional y dos testigos.*

- **Nueva autoridad**: requiere nombre, cargo y usuario único; se envía una solicitud a firmas de testigos. Con dos firmas, ejecute el acto para obtener el código de activación nuevo.
- **Nuevo código**: solicita con dos testigos invalidar la contraseña actual de otra autoridad y generar un código nuevo; el anterior deja de servir. Úselo si se perdió el código o la contraseña.
- **Cesar**: solicita con dos testigos inhabilitar la cuenta de otra autoridad sin borrar su historial. Debe quedar al menos una autoridad activada.
- **Reactivar con código**: solicita con dos testigos reactivar una cuenta inhabilitada y generar un código nuevo.
- Al crear o regenerar un código, el resultado se muestra **una sola vez** al ejecutar la solicitud; entréguelo impreso en sobre resellado. AulaMX solo guarda su hash.
- **Recuperación** (botón en el encabezado de la consola): permite a la autoridad autenticada regenerar sus propios códigos de recuperación personales tras confirmar su contraseña actual, invalidando los anteriores.
- **Rescate local de emergencia**: si la consola está inaccesible porque no hay ninguna autoridad activada o la única activada perdió su contraseña, el director(a) puede abrir **Usuarios → Abrir rescate de autoridades** en el equipo anfitrión y solicitar con dos testigos regenerar el código de esa autoridad (o crear una nueva si no hay ninguna activada y hay cupo). Con dos o más autoridades activadas el rescate queda bloqueado.

![Código de activación generado](img/manual/a06-codigo-autoridad.png)
*Figura 30. Resultado de un alta o regeneración: el código de activación se muestra una sola vez para copiarlo o imprimirlo.*

![Rescate local de autoridades](img/manual/a19-rescate-autoridades.png)
*Figura 30b. Rescate local de autoridades desde Usuarios, disponible solo en el anfitrión con cero o una autoridad activada; requiere dos testigos que firman desde su sesión.*

### Historial, evidencias y constancia

![Historial de actos](img/manual/a10-historial-actos.png)
*Figura 31. Historial de actos de autoridad con tipo, acta, responsable, motivo, referencias y firmas de testigos.*

- La pestaña **Actos** lista todos los actos del plantel: asignación, restitución o entrega de dirección; alta, cese, reactivación o regeneración de código de autoridades.
- **Ver evidencia** abre la fotografía o escaneo del oficio si se adjuntó; la consulta queda registrada en la bitácora. Puede descargar la imagen.
- **Constancia** abre un documento imprimible con datos del plantel, número de acta, fecha, acto, motivo, referencias, testigos y huella de evidencia. Use **Imprimir / Guardar PDF** para entregarlo al expediente escolar.

![Constancia de acto de autoridad](img/manual/a11-constancia.png)
*Figura 32. Constancia imprimible del acto de autoridad.*

![Evidencia fotográfica del acto](img/manual/a12-evidencia.png)
*Figura 33. Consulta de la evidencia fotográfica adjunta al acto.*

> **Operación independiente.** La dirección, los actos de autoridad, los testigos, los respaldos, los reportes y el cierre de ciclo funcionan completos en el plantel sin servidor central y sin internet. Un servidor central de secretaría, cuando exista, solo podrá recibir paquetes cifrados agregados; nunca será requisito para operar ni podrá desbloquear, autenticar o administrar la instalación local.

---

## 6. Privacidad y buenas prácticas para todo el personal

- **Contraseñas**: individuales, de al menos 10 caracteres con letras y números; no las comparta ni las anote en lugares visibles. Cambie la contraseña temporal en el primer ingreso.
- **Sesión**: cierre sesión al dejar el equipo; en el anfitrión use **Bloquear base ahora** si se retira, aunque el bloqueo automático esté activo.
- **Datos personales**: trate nombres, CURP, tutores, diagnósticos, PCA y asistencia como información confidencial. No los comparta fuera de las funciones escolares autorizadas.
- **Biometría**: inscriba rostros solo con consentimiento informado del padre, madre o tutor. AulaMX guarda plantillas matemáticas cifradas, no fotografías. Retire el consentimiento y elimine plantillas cuando corresponda.
- **Reconocimiento facial**: es una ayuda; la confirmación docente es obligatoria y no debe ser el único criterio de asistencia ni usarse para decisiones disciplinarias.
- **Reportes**: entregue boletas y listas solo a quienes corresponda; elimine descargas temporales de equipos compartidos o USB.
- **Respaldos**: recuerde al director(a) que verifique los respaldos y la custodia; no intente restaurar sin autorización.
- **Actos de autoridad**: custodie los códigos de activación impresos en sobre resellado; no los comparta por mensajería ni los muestre en pantallas ajenas. Verifique la identidad de los testigos y entregue la constancia impresa a quien corresponda.
- **Evidencia documental**: adjunte solo el oficio o escaneo necesario. AulaMX no valida su autenticidad y la conserva cifrada localmente; no se envía a sincronización futura ni se incluye en la exportación abierta.
- **Coberturas y suplencias**: no comparta la cuenta del docente ausente; pida a dirección/subdirección que asigne una cobertura temporal a la cuenta propia de quien cubre. Revise que la cobertura tenga vigencia correcta y que se finalice al reincorporarse el titular.
- **Incidentes**: si sospecha acceso no autorizado, pérdida de un equipo o de la custodia, avise de inmediato al director(a) o a la autoridad escolar y cambie contraseñas relacionadas.

---

## 7. Preguntas frecuentes

**¿Por qué no veo el botón de Configuración, Respaldos o Usuarios?**  
Son funciones exclusivas del director(a). Subdirección, docencia, secretaría y autoridad escolar ven solo las secciones de su rol; la autoridad usa una consola aislada sin datos académicos.

**¿Por qué la base aparece bloqueada?**  
Se reinició el equipo, pasó el tiempo de inactividad o alguien pulsó **Bloquear base ahora**. Un docente, subdirector(a) o director(a) debe iniciar sesión con su contraseña para desbloquearla; puede hacerlo desde el equipo anfitrión o desde su navegador en la red local. Secretaría y las cuentas de autoridad no pueden.

**No recuerdo la contraseña de mi cuenta.**  
Si es personal del plantel, pida al director(a) que la restablezca en **Usuarios**. Si es autoridad escolar, use **Restablecer contraseña de autoridad** con uno de sus códigos de recuperación personales; si no los conserva, otra autoridad puede generar un nuevo código de activación con dos testigos, o el director puede usar el rescate local de emergencia si solo hay una autoridad activada. La nueva contraseña o códigos se muestran una sola vez.

**¿Cómo recupero un respaldo?**  
El director entra a **Respaldos → Restaurar** (o **Restaurar un respaldo** en la pantalla de inicio si está bloqueada). Si el respaldo tiene custodia, deberá elegir una clave de autorización de recuperación, escribirla en AulaMX, generar el reto y teclearla también en la app custodia para obtener la respuesta. Antes de reemplazar la base se crea un respaldo previo.

**¿Qué pasa con los egresados después del cierre de ciclo?**  
Se guardan en un archivo cifrado independiente y se eliminan de la base activa. Dirección, subdirección y docentes pueden consultarlos en **Archivo escolar**; secretaría y autoridad no tienen acceso.

**¿Cómo se cambia o restituye al director(a)?**  
Solo existe un director(a) activo. La autoridad escolar puede asignar a un docente **o subdirector(a) activo**, crear una cuenta nueva o restituir a un director(a) inhabilitado desde su consola; el director(a) en funciones puede entregar voluntariamente la dirección desde **Usuarios**. El actor crea una solicitud y los testigos la firman desde su propia ventana abierta con su contraseña; con dos firmas se ejecuta el acto. Todo queda en el historial con constancia imprimible.

**¿Qué pasa si se pierde el código de una autoridad?**  
Otra autoridad activa genera un código nuevo desde **Autoridades → Nuevo código** con dos testigos. El código anterior queda invalidado; el nuevo no caduca por tiempo y es de un solo uso. No se puede cesar a la última autoridad activa.

**¿AulaMX necesita un servidor central de secretaría o internet?**  
No. AulaMX opera completo en el equipo anfitrión y la red local: base cifrada, roles, autoridades, testigos, respaldos, reportes y cierre de ciclo. No hay dependencia de un servidor central ni de internet. Cualquier sincronización futura con secretaría será opcional, por paquetes cifrados y sin dejar a los planteles sin servicio.

**¿Qué pasa si el director falta un día o el equipo se reinicia al inicio del turno?**  
La operación académica diaria no depende del director(a): docentes y subdirección pueden iniciar sesión, pasar lista, capturar calificaciones y generar reportes. Solo tareas exclusivas de dirección (cierre de ciclo, usuarios, respaldos, configuración) esperan o se cubren con una asignación/entrega de dirección por autoridad. En el paquete `.deb`, el servicio de AulaMX arranca automáticamente al encender el equipo aunque nadie esté presente en el anfitrión; la base permanece cifrada y bloqueada hasta que un docente, subdirector(a) o director(a) inicia sesión con su contraseña, ya sea en el anfitrión o desde su navegador en la red local. En ese momento la base se desbloquea al instante para todos. Secretaría y las cuentas de autoridad no pueden desbloquearla. Si el equipo se apaga por un corte de luz, el servicio vuelve solo y el siguiente login académico deja todo listo.

**¿Qué pasa si un docente enferma o falta? ¿Otro docente puede cubrir sin mezclar sus grupos?**  
Sí. Dirección o subdirección puede asignar una **cobertura temporal** en **Grupos → Cobertura**: elige al sustituto (otro docente, personal de dirección o un maestro de otro plantel dado de alta como docente), fechas y motivo. El grupo conserva a su docente oficial; el sustituto ve el grupo en **Coberturas temporales**, separado de sus propios grupos, y puede capturar asistencia, calificaciones, observaciones, PCA y reportes mientras esté activa. Los datos quedan en el expediente de los alumnos del grupo y la trazabilidad registra al sustituto que capturó; al terminar o finalizar la cobertura pierde acceso y el docente oficial ve todo lo capturado. Si se decide que el cambio sea definitivo, dirección puede pulsar **Hacer permanente** mientras la cobertura esté activa. Para un maestro de otro plantel debe crearse primero una cuenta de docente en **Usuarios** y que cambie su contraseña temporal.

**¿Se guardan fotografías de los alumnos?**  
No. Solo se guardan plantillas matemáticas cifradas obtenidas del rostro con consentimiento. Los fotogramas de la cámara se procesan localmente y se descartan.

**¿AulaMX se conecta a internet?**  
No. Todo funciona en el equipo anfitrión y la red local; no hay nube, telemetría ni descargas en tiempo de ejecución.

---

## 8. Referencias

- `docs/MANUAL_TECNICO.md`: instalación, red local, firewall, TLS, custodia, autoridades, respaldos y endurecimiento para soporte técnico.
- `docs/ARQUITECTURA.md`: detalles técnicos, criptografía y seguridad.
- `README.md`: visión general y limitaciones conocidas.
- `docs/sep/README.md`: documentación oficial SEP descargada.
