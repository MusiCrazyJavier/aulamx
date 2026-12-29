# AulaMX

**Control de asistencia y calificaciones para escuelas de educación básica en México, sin conexión a internet.**

AulaMX es una aplicación de escritorio y servidor local para planteles de **preescolar, primaria, secundaria y Centros de Atención Múltiple (CAM)**. Permite configurar el modelo educativo del plantel, administrar aulas y docentes, inscribir alumnos, tomar asistencia (manual o con reconocimiento facial local), capturar calificaciones y observaciones, analizar el desempeño con tableros, entregar reportes en PDF y Excel y gobernar la dirección mediante cuentas de autoridad escolar con dos testigos. Todo funciona en el equipo anfitrión y en la red local de la escuela, sin salidas a internet y sin depender de un servidor central.

> Estado: versión funcional 0.1.1. El backend, la seguridad, los reportes y la interfaz están implementados y probados de punta a punta. Las limitaciones conocidas se describen al final.

> **Aviso de independencia:** AulaMX es una herramienta **independiente y no oficial**. No cuenta con respaldo, aval, patrocinio ni vínculo institucional de la Secretaría de Educación Pública (SEP) ni de ninguna otra autoridad educativa. **No utiliza escudos, logotipos, símbolos oficiales ni elementos de identidad gráfica institucional.** Su diseño se elaboró tomando como referencia el marco normativo y los documentos públicos de la SEP, el DOF y el INAI obtenidos de internet y citados en `docs/sep/`; esa documentación pertenece a sus respectivas instituciones y se incluye únicamente como referencia normativa. Cada plantel o autoridad debe validar la normativa vigente y su uso concreto.

![Tablero de AulaMX](docs/img/dashboard.png)

## Contenido

- [Funcionalidades principales](#funcionalidades-principales)
- [Arquitectura](#arquitectura)
- [Inicio rápido](#inicio-rápido)
- [Primer uso](#primer-uso)
- [Roles y permisos](#roles-y-permisos)
- [Coberturas temporales de grupo](#coberturas-temporales-de-grupo)
- [Modelo académico SEP](#modelo-académico-sep)
- [Seguridad y privacidad](#seguridad-y-privacidad)
- [Llave maestra y app custodia](#llave-maestra-y-app-custodia)
- [Respaldos y restauración](#respaldos-y-restauración)
- [Red local y HTTPS](#red-local-y-https)
- [Reconocimiento facial](#reconocimiento-facial)
- [Reportes y tableros](#reportes-y-tableros)
- [Manuales](#manuales)
- [Pruebas](#pruebas)
- [Documentación oficial descargada](#documentación-oficial-descargada)
- [Limitaciones conocidas y siguientes pasos](#limitaciones-conocidas-y-siguientes-pasos)

## Funcionalidades principales

- **Configuración inicial guiada** en la primera ejecución: datos del plantel, tipo (preescolar, primaria, secundaria o CAM y su subtipo), modalidad, ciclo escolar y tres periodos de evaluación, custodia de la llave maestra, 1–3 cuentas de autoridad escolar con códigos de activación de un solo uso y entrega de credenciales iniciales aleatorias.
- **Aulas configurables**: el director crea los grupos, elige nivel/grado, asigna docente y, en CAM, agrega talleres. Los campos formativos, asignaturas o talleres evaluables se generan automáticamente según el modelo.
- **Alumnos**: alta y edición por docente, subdirección y dirección (secretaría solo inscribe y consulta); baja lógica por dirección o subdirección, historial conservado y PCA individual para CAM.
- **Coberturas temporales (suplencias)**: dirección o subdirección pueden asignar por fechas a otro docente, personal de dirección o un maestro de otro plantel (cuenta docente sin grupos) como cobertura de un grupo, sin cambiar al titular ni mezclar grupos. El sustituto ve el grupo en una sección separada de “Coberturas temporales”, captura asistencia/calificaciones/observaciones/PCA/reportes con trazabilidad a su cuenta, y al vencer o finalizar pierde el acceso. Puede convertirse en asignación permanente si se requiere.
- **Asistencia**: pase de lista diario manual (presente, ausente, retardo, justificado, observaciones) o con cámara. El reconocimiento facial propone coincidencias y el docente confirma antes de guardar.
- **Calificaciones**: captura por periodo; cualitativa con niveles de logro y observaciones, o numérica con las escalas oficiales. Observaciones por alumno y rubro.
- **Tableros**: panorama del plantel o de los grupos del docente, matriz de desempeño por grupo y campo, alumnos que requieren acompañamiento, tendencia por campo, asistencia por semana y áreas de oportunidad. Analítica por grupo y por alumno.
- **Reportes**: boletas/informes en PDF (preescolar, primaria, secundaria y CAM con PCA), concentrado de calificaciones en Excel, resumen ejecutivo del grupo en PDF, lista de asistencia en PDF y Excel. Historial de reportes.
- **Roles y gobierno escolar**: director(a) único titular activo, subdirector(a) de apoyo académico, testigo y sucesor elegible, docente, secretaría con vigencia y 1–3 cuentas de autoridad escolar con consola aislada. La dirección se asigna, restituye o entrega con dos testigos activos que firman desde su propia sesión mediante un aviso emergente; cada acto guarda evidencia opcional, historial y constancia imprimible.
- **Seguridad**: SQLCipher, Argon2id, XChaCha20-Poly1305, X25519, sesiones con cookie `HttpOnly`, CSRF por encabezado, bloqueo de intentos, bitácora de auditoría, códigos de activación y de recuperación de un solo uso guardados como hash, solicitudes de acto con firmas por sesión (sin compartir contraseñas), rescate local controlado y separación de la consola de autoridad del portal académico.
- **Respaldos**: copias `.aulamx` cifradas, automáticas diarias y manuales, restauración validada (incluso con la base bloqueada) y exportación abierta solo con llave maestra.
- **Cierre de ciclo y reinscripción**: asistente para el director que promueve, reinscribe o egresa a cada alumno, genera las aulas e inscripciones del ciclo siguiente y respalda antes de cambiar nada.
- **Archivo escolar cifrado**: los egresados se guardan en archivos `.aulamxarch` independientes, con clave propia, fuera de la base activa. Un visor de solo lectura los abre bajo demanda (director y docentes) y los cierra al terminar.
- **Red local**: servidor HTTPS con certificado propio (CA local descargable) para clientes en la misma red, sin internet.
- **Temas visuales**: Esmeralda, Océano, Atardecer, Uva, Grafito (oscuro) y Alto contraste.
- **Reconocimiento facial offline**: YuNet + SFace embebidos (38 MB), inferencia en CPU, sin descargas ni servicios externos. Solo se almacenan plantillas de 128 dimensiones cifradas, no fotografías.

## Arquitectura

```text
┌──────────────────────────── Equipo anfitrión ────────────────────────────┐
│  AulaMX escritorio (Tauri 2 / WebKitGTK o WebView2)                       │
│    └─ ventana → http://127.0.0.1:47821 (servidor local embebido en Rust)   │
│                                                                           │
│  Servidor Rust (Axum)                                                     │
│    ├─ /api/*        autenticación, académico, analítica, reportes…        │
│    ├─ HTTP local    127.0.0.1:47821 (solo bucle local)                    │
│    ├─ HTTPS LAN     0.0.0.0:47822 con CA y certificado propios           │
│    └─ interfaz web estática embebida (React compilado)                   │
│                                                                           │
│  Núcleo Rust (aulamx-core)                                                │
│    ├─ SQLCipher (rusqlite)   base cifrada + WAL + actas de autoridad     │
│    ├─ vault.json (0600)      DEK envuelta por contraseña de cada usuario  │
│    ├─ ONNX Runtime           YuNet + SFace embebidos                     │
│    ├─ reportes               PDF (printpdf) y XLSX (rust_xlsxwriter)      │
│    └─ respaldos .aulamx      SQLCipher + sobre cifrado + vault            │
└───────────────────────────────────────────────────────────────────────────┘
         ▲                                   ▲
         │ HTTPS local (LAN)                 │ códigos de reto/respuesta
┌────────┴──────────────┐          ┌─────────┴────────────────────────────┐
│ Navegador en la LAN   │          │ App custodia (otro dispositivo)      │
│ equipo docente,       │          │ aulamx-custodian · secreto X25519    │
│ dirección, secretaría │          │                                      │
│ o autoridad escolar   │          │                                      │
└───────────────────────┘          └──────────────────────────────────────┘
```

- **Backend y lógica**: Rust (Axum, Tokio, rusqlite/SQLCipher, ONNX Runtime, printpdf, rust_xlsxwriter).
- **Escritorio**: Tauri 2. La ventana abre el servidor local embebido; no usa IPC de Tauri ni recursos remotos.
- **Interfaz**: React + TypeScript + Vite, compilada a archivos estáticos que sirve el propio servidor Rust. Sin CDN, sin fuentes remotas, sin telemetría.
- **App custodia**: binario Rust independiente (`aulamx-custodian`) para el dispositivo de custodia.

### Estructura del repositorio

```text
├── crates/
│   ├── aulamx-core/       dominio, cripto, custodia, SQLCipher, analítica, reportes, visión
│   ├── aulamx-server/     API Axum, TLS local, estáticos, tareas de respaldo
│   └── aulamx-custodian/  app custodia (CLI interactiva y por argumentos)
├── src-tauri/             envoltura de escritorio Tauri 2
├── src/                   interfaz React/TypeScript
├── public/                favicon y recursos estáticos
├── models/                YuNet y SFace ONNX + licencias
├── docs/
│   ├── sep/               documentación oficial descargada + README con fuentes y SHA-256
│   ├── img/               capturas de la interfaz
│   ├── img/manual/        capturas de los manuales técnico y de usuario
│   ├── ARQUITECTURA.md    detalles técnicos y flujos de seguridad
│   ├── MANUAL_TECNICO.md  instalación, configuración, red, TLS, firewall y custodia
│   └── MANUAL_USUARIO.md  guía por rol (dirección, subdirección, docencia, secretaría y autoridad)
├── scripts/               descarga de docs y modelos, preparación de SFace
├── Cargo.toml             workspace Rust
├── package.json           dependencias de la interfaz
└── Makefile               atajos de compilación y pruebas
```

Más detalle en [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md).

## Inicio rápido

### Requisitos

- **Rust** estable ≥ 1.92 (probado con 1.100) y Cargo.
- **Node.js** ≥ 20 y npm (probado con Node 26).
- **Linux** (probado): `build-essential`, `pkg-config`, `libssl-dev`, `libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `librsvg2-dev`, y para cámara en el WebView: `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`. El primer build compila SQLCipher y OpenSSL embebidos, por lo que tarda unos minutos.
- **Windows**: Rust MSVC, Node.js, WebView2 (Tauri lo instala si falta) y las herramientas de Visual Studio. No se compiló en Windows en este entorno; el código de plataforma está aislado.
- Para regenerar modelos: Python 3 con `onnx` (solo si se descargan de nuevo; los modelos ya están incluidos).

### Compilar y ejecutar

```bash
# 1. Interfaz
npm install
npm run build

# 2. Pruebas del núcleo
cargo test -p aulamx-core

# 3. App de escritorio (modo desarrollo)
cargo run -p aulamx
# o binario de escritorio ya compilado:
#   ./target/debug/aulamx

# 4. Servidor + navegador (útil para desarrollo o servidor sin ventana)
cargo run -p aulamx-server -- --data-dir ~/.local/share/aulamx
# abrir http://127.0.0.1:47821

# 5. App custodia (en otro dispositivo; ver más abajo)
cargo build --release -p aulamx-custodian
./target/release/aulamx-custodian init
```

Para empacar instaladores de escritorio:

```bash
make bundle-deb                          # Debian/Ubuntu: .deb con servidor + systemd
# cargo tauri build --bundles appimage   # AppImage portable (requiere preparar el binario del servidor)
# cargo tauri build                      # todos los formatos nativos (ver Makefile)
```

En Linux el paquete `.deb` queda en `target/release/bundle/deb/` e instala los binarios `aulamx` y `aulamx-server`, la unidad `aulamx.service` de systemd y los scripts de alta/baja. El binario incluye la interfaz y los modelos ONNX; no descarga nada al ejecutarse. Los paquetes de Windows/macOS deben compilarse en esas plataformas (no se generaron en este entorno).

- **Paquete `.deb` (servicio del sistema)**: crea el usuario sin privilegios `aulamx`, guarda los datos en `/var/lib/aulamx` (permisos `0700`) y habilita `aulamx.service`, que arranca automáticamente al encender el equipo. La app de escritorio detecta el servicio activo en `127.0.0.1:47821` y se conecta a él (no abre una segunda instancia). Si existe exactamente una instalación anterior en `/home/*/.local/share/mx.aulamx.app`, el instalador migra esos datos a `/var/lib/aulamx`; si hay varias, no toca nada y debe migrarlos manualmente.
- **App de escritorio sin servicio** (desarrollo u otras plataformas): guarda sus datos en el directorio de datos de aplicación de Tauri (`mx.aulamx.app`, p. ej. `~/.local/share/mx.aulamx.app` en Linux).
- **Servidor independiente**: usa el directorio indicado con `--data-dir` (por defecto `~/.local/share/aulamx`). **No mezcle ambos directorios** salvo que sepa lo que hace.

### Variables de entorno útiles

- `AULAMX_DATA_DIR`: directorio de datos para `aulamx-server`.
- `AULAMX_CUSTODIAN_STATE`: ruta del archivo de custodia (por defecto `~/.local/share/aulamx-custodian/custodia.json`).
- `AULAMX_CUSTODIAN_PASSPHRASE`: solo para automatización/pruebas; en uso real la app custodia pide la contraseña sin eco.
- `RUST_LOG=info` (o `debug`) para la verbosidad del servidor.

## Primer uso

1. **Prepare la custodia (recomendado antes de empezar).** En el dispositivo de custodia (otro equipo o USB resguardada por el director):

   ```bash
   aulamx-custodian init
   ```

   Defina una contraseña maestra y copie el **código de inscripción** (`AMXE1.…`). Guarde el archivo de custodia y la contraseña en lugares separados.

2. **Abra AulaMX en el equipo anfitrión.** Se muestra el asistente de configuración inicial:
   - Datos del plantel (nombre, CCT, turno, entidad, municipio, domicilio, teléfono, responsable).
   - Modelo educativo: preescolar, primaria, secundaria o CAM (Básico, Básico con Formación para el Trabajo o Laboral), modalidad y, en primaria, el esquema de captura (campos o asignaturas).
   - Ciclo escolar y tres periodos de evaluación.
   - Código de inscripción de la custodia (o marcar “configurar después”, no recomendado).
   - **Autoridades escolares**: de 1 a 3 cuentas con nombre, cargo y usuario. Cada una recibe un código de activación de un solo uso, sin caducidad, que solo se guarda como hash.
3. **Guarde las credenciales iniciales.** Se crean `director`, `docente` y `secretaria` con contraseñas aleatorias de un solo uso. La cuenta de secretaría nace **inactiva**. Se muestran además los **códigos de activación de autoridades** (una sola vez) y el **código de importación** para la app custodia.
4. **Importe la instalación en la custodia.** En el dispositivo de custodia:

   ```bash
   aulamx-custodian import
   # pegar el código AMXI1.… que mostró AulaMX
   ```

5. **Inicie sesión como director** con la contraseña temporal y cámbiela. Después:
   - Cree los grupos en **Grupos** y asigne docentes.
   - Indique al docente que inicie sesión con su contraseña temporal; deberá cambiarla y luego dará de alta a sus alumnos.
   - Active la cuenta de secretaría con vigencia cuando se requiera su apoyo formal (Usuarios → Editar → activar; luego Restablecer contraseña para entregar una temporal).
   - Cree un subdirector(a) si se requiere apoyo académico y un segundo testigo; no tendrá acceso a administración, respaldos, configuración, cierre ni exportación.
   - Indique a cada autoridad que active su cuenta desde **Activar cuenta de autoridad escolar** en el inicio de sesión (con la base desbloqueada), usando el código impreso y definiendo su contraseña. Recibirá cinco códigos de recuperación personales que debe guardar; después entrará a su consola aislada.

> Las contraseñas iniciales no se pueden recuperar desde la aplicación: si se pierden antes del primer ingreso, el director puede restablecer las del portal desde **Usuarios**. Si se pierde un código de activación, otra autoridad lo regenera con dos testigos. Si se pierde la contraseña de una autoridad, puede restablecerla con uno de sus códigos de recuperación personales; si no los conserva, otra autoridad puede generarle un código nuevo o usarse el rescate local de emergencia cuando solo hay una autoridad activada.

## Roles y permisos

| Acción | Director(a) | Subdirector(a) | Docente | Secretaría | Autoridad escolar |
|---|---|---|---|---|---|
| Titular de la dirección | Único activo; entrega voluntaria con 2 testigos | — | — | — | Asigna, restituye o recibe entrega con 2 testigos |
| Configuración inicial, custodia y configuración | ✔ | — | — | — | — |
| Crear/editar grupos y asignar docente | ✔ | ✔ | — | — | — |
| Ver grupos y alumnos | Todos | Todos | Solo sus grupos | Todos (consulta) | — |
| Inscribir alumnos | ✔ | ✔ | ✔ en sus grupos | ✔ en grupos activos | — |
| Editar datos del alumno y consentimiento | ✔ | ✔ | ✔ en sus grupos | — | — |
| Baja lógica de alumnos | ✔ (con motivo) | ✔ (con motivo) | — | — | — |
| Asistencia, calificaciones, PCA y analítica | ✔ | ✔ | ✔ en sus grupos | Solo reportes de asistencia | — |
| Reconocimiento facial (con consentimiento) | ✔ | ✔ | ✔ en sus grupos | — | — |
| Boletas y reportes | ✔ | ✔ | ✔ en sus grupos | Solo asistencia PDF/XLSX | — |
| Archivo escolar (solo lectura) | ✔ | ✔ | ✔ | — | — |
| Cierre de ciclo | ✔ | — | — | — | — |
| Usuarios, bitácora, respaldos y exportación | ✔ | — | — | — | — |
| Desbloquear base al iniciar sesión / bloquear | ✔ | ✔ | ✔ | — | — |
| Firmar como testigo de actos de autoridad | — (es actor en la entrega) | ✔ | ✔ | ✔ (activa y vigente) | — |
| Consola de autoridad: actos y cuentas de autoridad | — (solo entrega voluntaria) | — | — | — | ✔ |

Las cuentas de autoridad no aparecen en la lista de usuarios del portal ni pueden abrir rutas académicas. Ningún alumno se elimina físicamente: la baja es lógica, conserva historia académica y de asistencia, elimina plantillas faciales y queda auditada.

### Autoridades escolares, dirección única y subdirección

- **Autoridades**: 1–3 cuentas creadas en el levantamiento inicial (o la primera en una instalación v2 existente, desde el anfitrión y con dos testigos). Usan usuario y contraseña convencional sin caducidad forzada; el código de activación es de un solo uso, sin caducidad por tiempo y solo se guarda como hash. No usan biometría ni TOTP, no tienen llave de la base, no pueden desbloquearla y no acceden al portal general.
- **Consola aislada de autoridad**: permite asignar, restituir o promover director(a) (incluido un subdirector(a) activo); crear, cesar, reactivar o regenerar códigos de autoridades; consultar el historial de actos, abrir la evidencia fotográfica del oficio si existe y emitir una constancia imprimible (o guardar como PDF). Todo acto exige **dos testigos activos distintos** (docente, secretaría o subdirección): el actor crea una solicitud, cada testigo recibe un **aviso emergente en su propia ventana abierta**, revisa el acto/evidencia y firma o rechaza con su contraseña en su dispositivo; cuando hay dos firmas, el actor ejecuta el acto. No se comparten contraseñas de testigos ni se aceptan en la petición del actor.
- **Códigos de recuperación y rescate**: al activar su cuenta, cada autoridad recibe cinco códigos personales de un solo uso (`AMXRC1.…`, solo hash) para restablecer su contraseña sin depender de otra autoridad. Si se pierden los códigos de activación o la única autoridad activada pierde el acceso, el director(a) en el equipo anfitrión puede solicitar un **rescate local** con dos testigos cuando hay cero o una autoridad activada; con dos o más, debe intervenir otra autoridad.
- **Dirección única**: solo hay un director(a) activo a la vez. Al asignar o restituir se inhabilita al anterior (puede restituirse después); el director en funciones puede entregar voluntariamente la dirección desde **Usuarios**. El nuevo titular recibe contraseña temporal. El historial de cuentas se conserva: no hay borrado físico de autoridades ni de directores.
- **Evidencia documental opcional**: fotografía o escaneo del oficio (JPG/PNG/WebP normalizado a JPEG), referencia del oficio, motivo administrativo y nota de ubicación del original. La app **no valida la autenticidad** del documento; la evidencia se guarda cifrada en la base local, no se incluye en la exportación abierta y queda fuera de la futura sincronización central.
- **Subdirección**: rol separado con apoyo académico (grupos, alumnos, bajas lógicas, asistencia, calificaciones, PCA, analítica, rostro, reportes y archivo), desbloqueo al iniciar sesión y bloqueo manual de la base, y firma como testigo; **sin** administración de usuarios, respaldos, custodia, configuración, cierre de ciclo ni exportación.
- **Protección frente al director**: el portal no crea, edita ni restablece cuentas de autoridad ni modifica a otros directores; las cuentas de autoridad y directores anteriores están protegidos en el núcleo y en la API.

### Coberturas temporales de grupo

- **Quién puede cubrir**: cualquier cuenta activa de **docencia**, **subdirección** o **dirección**. Para un maestro de otro plantel, primero se le crea una cuenta de docente en **Usuarios** (sin grupos oficiales) y se le entrega su contraseña temporal; después aparece como candidato a cobertura.
- **Quién asigna**: dirección o subdirección, desde **Grupos → Cobertura** de cada grupo. Se elige sustituto, fecha de inicio, fecha de fin opcional (vacío = hasta nuevo aviso) y motivo. No se permiten coberturas solapadas en el mismo grupo.
- **Qué ve el sustituto**: una sección **Mis grupos oficiales** y otra **Coberturas temporales**; el selector de grupo indica “Cobertura temporal hasta…” y nunca fusiona alumnos de sus grupos con el cubierto. Mientras está activa puede consultar y capturar asistencia, calificaciones, observaciones, PCA, alumnos y reportes del grupo cubierto.
- **Qué pasa con los logros**: se guardan en el expediente de los alumnos y del grupo, no en una cuenta personal. La trazabilidad (`registrado_por`, `actualizado_por`, auditoría) identifica al sustituto que capturó; el docente oficial conserva su acceso durante la cobertura y al volver ve todo lo capturado.
- **Finalizar o hacer permanente**: al terminar la fecha, o si dirección pulsa **Finalizar**, el sustituto pierde acceso. Si la cobertura está activa, **Hacer permanente** cambia al docente oficial del grupo por el sustituto, cierra la cobertura como convertida y deja registro del titular anterior. Cambiar el docente oficial manualmente, desactivar el grupo o cerrar el ciclo finaliza las coberturas abiertas.
- **Interfaz**: `docs/img/manual/c01b-cobertura-creada.png`, `c02-docente-cobertura.png`, `c03-confirmar-permanente.png`, `c04-cobertura-permanente.png`, `c05-docente-oficial.png`.

### Operación independiente del servidor central

AulaMX opera completo en el plantel: base cifrada, desbloqueo, roles, consola de autoridad, dos testigos, firmas, evidencias, constancias, respaldos, reportes, cierre de ciclo y archivo escolar funcionan **sin internet y sin servidor central de secretaría**. Si en el futuro existe un servidor central, será solo un receptor/agregador de paquetes cifrados por ciclo: no podrá autenticar, desbloquear, administrar ni dejar sin servicio al plantel, y la base local seguirá siendo la fuente de verdad. La cola de salida, los acuses y los paquetes versionados son visión futura aún no implementada.

### Inicio de turno y ausencia del director

- **Arranque automático**: el paquete `.deb` instala `aulamx.service` (systemd). El servidor arranca solo al encender el equipo aunque nadie haya iniciado sesión gráfica, corre como el usuario de sistema `aulamx` y se reinicia si falla. La app de escritorio reutiliza ese servicio; en desarrollo o sin systemd, la app arranca el servidor embebido.
- **Base bloqueada al arrancar y desbloqueo inmediato por login**: tras un reinicio la base queda cifrada y bloqueada. Cuando un docente, subdirector(a) o director(a) activo inicia sesión con su contraseña —**desde el equipo anfitrión o desde su propio navegador en la red local**— la base se desbloquea al instante para todos y el desbloqueo queda auditado con su origen. Secretaría y la autoridad no pueden desbloquearla. El bloqueo automático por inactividad (15 min por defecto) vuelve a bloquearla y el siguiente login académico la desbloquea de nuevo.
- **Si el director falta un día**: la operación académica diaria continúa con docentes y/o subdirección; solo las tareas exclusivas de dirección (cierre, usuarios, respaldos, configuración) esperan o se cubren mediante acto de autoridad/entrega. Si al inicio del turno solo está secretaría, la base no se puede desbloquear hasta que llegue un docente, subdirector(a) o director(a).
- **Sin auto-desbloqueo sin credenciales**: el servicio nunca guarda ni libera la DEK automáticamente; siempre exige un inicio de sesión académico válido. La configuración inicial y la restauración con la base bloqueada siguen siendo locales al anfitrión.

## Modelo académico SEP

AulaMX se basa en el **Plan de Estudio 2022** y en el **Acuerdo 10/09/23** (vigente, avalado por la SCJN en 2026). Los documentos están en [`docs/sep`](docs/sep/README.md).

- **Campos formativos**: Lenguajes; Saberes y Pensamiento Científico; Ética, Naturaleza y Sociedades; De lo Humano y lo Comunitario.
- **Tres periodos** de evaluación por ciclo, configurables en fechas y nombres.
- **Preescolar (Fase 2)**: sin números. Niveles de logro y observaciones por campo en cada periodo. Acreditación por cursar el grado.
- **Primaria (Fases 3–5)**: por campos formativos. 1.º: 6–10 y acreditación por cursar el grado; 2.º a 6.º: 5–10, acreditación con promedio final mínimo de 6 en los campos. Opción configurable para capturar por asignaturas y calcular el promedio de cada campo.
- **Secundaria (Fase 6)**: 5–10 por disciplina. Promedio final mínimo de 6; hasta 4 disciplinas no acreditadas permiten regularización, 5 o más implican repetir grado. Educación Socioemocional/Tutoría se registra pero no acredita. Las disciplinas por grado (Geografía solo en 1.º; Biología, Física y Química según el grado) están definidas en el catálogo.
- **CAM**: evaluación cualitativa por campos y/o talleres; PCA por alumno (diagnóstico/barreras, apoyos, ajustes razonables, metas) incluida en el informe de evaluación. Los talleres se configuran por aula; en Formación para la Vida y el Trabajo son los rubros evaluables.
- **Inicial** (en CAM): cuatro campos con evaluación cualitativa.
- La asistencia se registra y reporta como referencia; **no es criterio único de acreditación**.

El informe PDF de AulaMX se inspira en los formatos de boleta de la DGAIR (2025–2026), pero no sustituye los documentos oficiales de control escolar ni incluye firma electrónica o folio oficial.

## Seguridad y privacidad

### Qué se protege y cómo

- **Base de datos**: SQLCipher con clave aleatoria de 256 bits (DEK). El archivo `.db` no es legible sin la DEK. Se activan `cipher_memory_security`, WAL, `foreign_keys`, `secure_delete`, `temp_store=MEMORY` y `trusted_schema=OFF`.
- **Contraseñas**: Argon2id (19 MiB, 2 pasadas, 1 hilo) con sal aleatoria; nunca se guardan en claro. La DEK se envuelve por usuario con una clave derivada de su contraseña (Argon2id + XChaCha20-Poly1305) y se guarda en `vault.json` (`0600`, escritura atómica). Política de 10 a 256 caracteres con letra y número; las contraseñas generadas evitan sesgo de módulo y no tienen valores fijos de reserva.
- **Sesiones**: token aleatorio de 32 bytes; solo se almacena su SHA-256 en memoria. Cookie `HttpOnly`, `SameSite=Strict` y `Secure` en LAN HTTPS. Expiración absoluta de 24 h e inactividad de 8 h. La llave maestra queda ligada a la **sesión concreta** y se revoca al cerrar sesión o cambiar contraseña.
- **Bloqueo de la base**: automático tras los minutos de inactividad configurados (15 por defecto, 5–240 o 0 para desactivar) y manual con el botón **Bloquear base ahora** (solo transporte local, docente, subdirector o director). Cierra SQLCipher, limpia la DEK de memoria y revoca sesiones, concesiones y retos. Solo docente, subdirección o dirección pueden desbloquearla al iniciar sesión, ya sea en el anfitrión o desde la red local; secretaría y autoridad no (la autoridad no tiene envoltura de DEK). El desbloqueo por login registra `base_desbloqueada` con el origen.
- **Retos de custodia autenticados (`AMXQ2`)**: en el flujo normal el reto incluye HMAC-SHA256 derivado de la DEK; en recuperación se autentica con una clave de autorización de recuperación (mínimo 10 caracteres) que el operador teclea en AulaMX y en la app custodia. La custodia verifica la firma y la vigencia antes de responder `AMXR2`.
- **CSRF y origen**: las operaciones no-GET exigen `X-Requested-With: AulaMX`; se valida el encabezado `Host` contra los nombres/IP locales del equipo (anti-DNS rebinding), que `Origin` coincida con `Host` y se rechazan peticiones de API `Sec-Fetch-Site: cross-site`. No hay CORS abierto.
- **Fuerza bruta**: bloqueo de 5 minutos tras 5 fallos por cuenta, límite global de 120 intentos de acceso por minuto y verificación Argon2id señuelo para usuarios inexistentes. Un intento fallido con la base bloqueada nunca la deja desbloqueada.
- **Tamaños de entrada**: límite general de 24 MB en la API, 16 KB en login/cambio de contraseña, 64 KB en configuración inicial y 512 MB solo para subir respaldos; imágenes de cámara a 12 MB y 48 megapíxeles máximos antes de decodificar.
- **Primer ingreso**: toda cuenta con contraseña temporal queda restringida a cambiar contraseña antes de cualquier otra operación. Las autoridades no reciben contraseña temporal: activan su cuenta con el código de un solo uso y `must_change_password=0`.
- **Roles**: verificados en el servidor en cada endpoint; no dependen de la interfaz. Docentes solo acceden a sus grupos y a su propio historial de reportes. Subdirección accede a lo académico pero no a administración, respaldos, configuración, cierre, exportación ni consola de autoridad. La autoridad solo usa su consola aislada, su cambio/recuperación de contraseña y la aprobación de solicitudes como testigo; no accede a rutas académicas.
- **Autoridades**: contraseña convencional sin caducidad, código de activación de un solo uso sin caducidad guardado como SHA-256, cinco códigos personales de recuperación de un solo uso (también hash), máximo 3 activas, sin borrado físico, con dos testigos obligatorios por acto y conservación de al menos una autoridad activa. Los testigos firman desde su propia sesión y ventana abierta con su contraseña, que nunca viaja al actor ni se guarda; las solicitudes vencen a las 24 h y el rechazo de un testigo las cierra. El rescate local solo funciona en el anfitrión, con director, dos testigos y cero o una autoridad activada. Las cuentas de autoridad no tienen biometría ni TOTP ni wrap de DEK. Los cambios de dirección o de cuentas de autoridad invalidan sesiones relacionadas y quedan en `authority_acts` y `audit_log`.
- **Evidencia de actos**: opcional, normalizada a JPEG en servidor, con límites de 8 MB, 10 000 px por lado y 40 MP antes de decodificar; los testigos la ven antes de firmar y su consulta queda auditada. No se incluye en la exportación abierta (`authority_act_documents`, `authority_sign_requests` y los códigos de recuperación/activación se eliminan) ni en la futura sincronización central.
- **Coberturas temporales**: solo dirección/subdirección las crean/finalizan/convierten; el grupo mantiene su docente oficial salvo conversión permanente explícita. El acceso se calcula por fecha local y estado de la cobertura en cada carga de grupo; no se copian datos de alumnos y las capturas quedan atribuidas al usuario real. Cambios de docente oficial, desactivación del grupo y cierre de ciclo cierran coberturas abiertas.
- **Auditoría**: inicios de sesión, cambios de contraseña, usuarios, grupos, alumnos, bajas, PCA, asistencia, calificaciones, rostros, reportes, respaldos, restauración, llave maestra y exportación.
- **Datos biométricos**: consentimiento explícito; solo plantillas de 128 dimensiones (512 bytes) cifradas dentro de la base; sin fotografías. Al retirar el consentimiento o dar de baja se eliminan las plantillas.
- **Reconocimiento facial**: umbral y margen entre el primer y segundo alumno; si dos alumnos quedan demasiado cerca la lectura se descarta como ambigua. En el pase con cámara, el marcado automático exige dos lecturas consecutivas del mismo alumno y la confirmación docente sigue siendo obligatoria.
- **Respaldo y restauración**: envelope autenticado; el encabezado y la clave de respaldo se sellan con la DEK; para restaurar o exportar se requiere la llave maestra de 24 h (o la sesión actual del director solo si la instalación no tiene custodia y la base está abierta). La restauración verifica la copia re-cifrada antes de instalarla, revierte archivos si falla y revoca todas las sesiones; las copias temporales son privadas y efímeras. La exportación abierta (**SQLite sin cifrar**) omite las plantillas biométricas, la evidencia fotográfica de actos y los códigos de activación.
- **Red local acotada**: el listener HTTPS LAN se liga únicamente a la IPv4 local anunciada, no a todas las interfaces del equipo. La lista blanca de `Host` y la validación de `Origin` siguen aplicando; el firewall del anfitrión debe limitar además el puerto `47822` a la subred escolar.
- **Archivo escolar**: cada `.aulamxarch` se verifica con `quick_check` y conteos antes de eliminar egresados; al consultarlo se valida nombre seguro, tamaño y SHA-256 registrados y se abre en solo lectura. Los nombres fuera de `archives/` y archivos alterados se rechazan.
- **TLS local**: CA propia generada en el anfitrión; el certificado del servidor se renueva al arrancar para incluir las IP actuales. La CA se conserva. Llaves privadas y directorios de datos se crean con permisos `0600`/`0700` y escritura atómica.
- **Cabeceras**: CSP restrictiva (sin scripts inline), `X-Content-Type-Options`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Permissions-Policy` (solo cámara para el propio origen), COOP/CORP `same-origin`, `Cache-Control: no-store` en toda la API y errores internos genéricos (el detalle queda solo en el registro local).
- **Escritorio Tauri**: CSP restrictiva, navegación de la ventana limitada al servidor local (`127.0.0.1` en el puerto de la app; se permiten `blob:`/`data:` para descargas), descargas saneadas sin rutas ni nombres reservados de Windows.
- **Sin red externa**: la aplicación no realiza solicitudes a internet; la interfaz no carga CDN, fuentes ni analítica.

### Límites de seguridad (importante)

- AulaMX protege los datos **en reposo** y controla el acceso **a través de la aplicación**. Un administrador del sistema operativo con acceso al equipo anfitrión y a la memoria del proceso mientras la base está desbloqueada, o malware con privilegios, puede eludir controles de la aplicación. Use equipos con disco cifrado (BitLocker/LUKS), sesión bloqueada, antivirus y respaldos separados.
- La custodia en otro dispositivo evita que robar solo el anfitrión permita recuperar la llave maestra. Si el director guarda la app custodia, su contraseña y el equipo anfitrión en el mismo lugar, la protección práctica disminuye.
- El reconocimiento facial **no incluye detección de vida (anti-spoofing)**. Una fotografía podría confundir al modelo. Por eso solo genera sugerencias y el docente debe confirmar antes de guardar; para grupos con mayor riesgo se recomienda asistencia manual o supervisión directa.
- La exportación abierta de la base produce un SQLite **sin cifrar**; es una operación sensible, local al anfitrión, que exige rol director y llave maestra vigente, y queda auditada.
- La restauración con la base bloqueada deja la base abierta tras aplicarla (sin sesiones); el siguiente paso es iniciar sesión con las credenciales restauradas.
- El cumplimiento legal (aviso de privacidad, consentimiento, derechos ARCO, normativa estatal) es responsabilidad de la escuela. AulaMX provee controles técnicos y un módulo de consentimiento, no asesoría jurídica.
- Los archivos de respaldo contienen el vault con las contraseñas envueltas; si se roban, un atacante podría intentar fuerza bruta sobre ellas (mitigada por Argon2id).
- La clave de autorización de recuperación no se guarda en disco ni en el respaldo: si el operador la olvida, puede elegir una nueva en el siguiente intento de restauración. Debe ser fuerte y no reutilizarse; es la única barrera añadida frente a un reto de recuperación falsificado.
- El servidor LAN se liga a la IPv4 local seleccionada al arrancar; si el equipo cambia de red o de IP, reinicie AulaMX. Aun así, limite el puerto `47822` por firewall/Segmento de red y no lo exponga en redes de invitados.
- Los respaldos y archivos de ciclos cerrados deben copiarse fuera del equipo; la protección de la carpeta de respaldos depende de los permisos del sistema operativo y del cifrado del disco.
- La app custodia se distribuye como CLI; su passphrase y la clave de recuperación pueden residir en el entorno solo en automatización/pruebas (`AULAMX_CUSTODIAN_PASSPHRASE`, `AULAMX_CUSTODIAN_RECOVERY_PIN`), no en uso cotidiano.

## Llave maestra y app custodia

La app custodia es un binario Rust separado que se ejecuta en otro dispositivo. Guarda una clave privada X25519 cifrada con una contraseña maestra (Argon2id + XChaCha20-Poly1305). El archivo de custodia incluye las DEK de las instalaciones importadas, cada una dentro del contenedor cifrado.

### Flujo

1. **Inscripción**: en AulaMX (configuración inicial o Respaldos → Custodia) se pega el código `AMXE1.<huella>.<clave_pública>` de la custodia. AulaMX sella la DEK para esa clave pública (X25519 efímero + HKDF + XChaCha20) y devuelve un código de importación `AMXI1.…` firmado por la propia clave de custodia. En la custodia se ejecuta `aulamx-custodian import` y se pega el código.
2. **Reto**: AulaMX genera un reto `AMXQ2.<D|P>.<bóveda>.<payload+HMAC>`, válido 10 minutos y de un solo uso. Se muestra en pantalla para copiarlo.
   - **D**: el HMAC se deriva de la DEK de la instalación (flujo normal con la base desbloqueada).
   - **P**: para recuperación se deriva de una clave de autorización de recuperación que el operador escribe en AulaMX y vuelve a teclear en la app custodia; no se guarda en el respaldo.
3. **Respuesta**: en la custodia se ejecuta `aulamx-custodian respond` y se pega el reto. La custodia:
   - verifica el HMAC del reto, su ventana de vigencia y que corresponda a una bóveda importada:
   - recupera la DEK de la instalación,
   - calcula un secreto ECDH entre su clave privada y la clave efímera del reto,
   - deriva una clave de respuesta con HKDF usando el reto, la bóveda y el **día UTC actual** (la clave cambia cada 24 h),
   - cifra la DEK con esa clave y devuelve `AMXR2.<día>.<criptograma>`.
4. **Validación**: AulaMX comprueba que el reto sea suyo, que no haya expirado, que el día UTC coincida (se tolera el día anterior por desfase de reloj) y descifra la DEK. Emite una autorización de **24 horas** ligada a la sesión concreta del director. La DEK no viaja en claro y la respuesta no sirve para otro reto ni para otro equipo.
5. La autorización se pierde al reiniciar el servidor, al cerrar esa sesión o al cambiar/invalidar la contraseña. Un reto no se puede reutilizar ni responder desde otra sesión. En recuperación, si la clave de autorización no coincide, la custodia rechaza el reto antes de responder.

### Uso de la app custodia

```bash
# Interactiva (menú)
aulamx-custodian

# Por argumentos
aulamx-custodian init [--state ARCHIVO] [--force]
aulamx-custodian import [CÓDIGO] [--state ARCHIVO]
aulamx-custodian respond [RETO] [--state ARCHIVO]
aulamx-custodian status [--state ARCHIVO]
```

- `init` crea el archivo de custodia (0600) y muestra el código de inscripción.
- `import` añade o actualiza una instalación a partir del código de importación de AulaMX.
- `respond` imprime la respuesta para un reto vigente.
- `status` lista las instalaciones importadas (pide la contraseña).

**Si se pierde el archivo de custodia o su contraseña**, no se podrán restaurar respaldos en un equipo nuevo ni obtener la llave maestra. Los usuarios y directores aún pueden entrar a la instalación original con sus contraseñas. Guarde copias del archivo de custodia en un lugar seguro y separado.

## Respaldos y restauración

- **Formato `.aulamx`**: `AULAMXBAK1` + longitud del encabezado + encabezado JSON + base SQLCipher. La base se cifra con una clave aleatoria de respaldo; esa clave se envuelve con una clave derivada de la DEK. El encabezado incluye el vault (contraseñas envueltas, custodia) y se autentica dentro del AAD del cifrado. Cualquier alteración del encabezado o de la base invalida la restauración.
- **Creación**: automática diaria (mientras el servidor esté abierto y la base desbloqueada) y manual desde **Respaldos**. Se conservan los últimos N respaldos automáticos (configurable, 3–365). Los manuales y previos a restauración no se podan.
- **Carpeta**: por defecto `<datos>/backups`; el director puede cambiarla desde el equipo anfitrión a una USB o NAS local montado.
- **Restauración con la base abierta** (director): Respaldos → Restaurar → elegir archivo → validar con reto de custodia (o sesión actual si no hay custodia y es la misma instalación) → revisar resumen → aplicar. Antes de reemplazar se crea un respaldo `previo_restauracion`. Se cierran todas las sesiones.
- **Restauración con la base bloqueada** (equipo reiniciado): en la pantalla de inicio de sesión, “Restaurar un respaldo”, el archivo se sube y valida igual; al aplicar, la base queda abierta con el vault restaurado y se inicia sesión con las credenciales de la copia.
- **Validaciones**: firma del sobre, SHA-256 de la base, integridad SQLCipher, esquema, compatibilidad del vault con los usuarios y conteos. La copia restaurada se re-cifra con la DEK del vault restaurado. En una restauración con custodia desde AulaMX se captura una clave de autorización de recuperación (10+ caracteres) que debe teclearse igual en la app custodia; la custodia valida HMAC y vigencia (`AMXQ2.P` → `AMXR2`).
- **Exportación abierta**: solo en el anfitrión, con rol director y llave maestra vigente; genera un SQLite sin cifrar **sin plantillas biométricas, sin evidencia de actos y sin códigos de activación**, y lo registra en la bitácora. Úsela solo para auditoría o migración autorizada y elimínela al terminar.

## Cierre de ciclo, reinscripción y archivo escolar

### Flujo de cierre (solo director)

1. El director entra a **Cierre de ciclo**. AulaMX muestra los grupos activos del ciclo actual y, para cada alumno, un destino sugerido:
   - **Promover**: pasa al siguiente grado o nivel. En escuelas regulares solo aplica si el grado no es terminal; en CAM puede cruzar de nivel (inicial → preescolar → primaria → secundaria → formación para la vida y el trabajo cuando el CAM es Básico con FpT o Laboral).
   - **Continuar / repetir**: se queda en el mismo grado y nivel (repetición o permanencia en CAM).
   - **Egresar**: se guarda en el archivo cifrado y se elimina de la base activa.
2. Valores sugeridos: en preescolar 3.º, primaria 6.º y secundaria 3.º de escuelas regulares se sugiere **egresar**; en los demás grados, **promover**. En CAM se sugiere **promover** cuando hay siguiente nivel y **continuar** cuando no lo hay (nunca se egresa automáticamente a un alumno de CAM). El director puede cambiar el destino de un alumno o aplicar uno a todo el grupo.
3. Se revisan el ciclo nuevo (nombre, fechas y tres periodos; se proponen fechas del siguiente ciclo) y el resumen: promovidos, continuidad y egresados.
4. Al confirmar, AulaMX:
   - crea un respaldo completo etiquetado **`previo_cierre`** (si falla, no continúa);
   - si hay egresados, crea un archivo cifrado `.aulamxarch` con sus expedientes (datos, calificaciones, observaciones, asistencias y PCA) y lo valida;
   - en una sola transacción: registra el archivo, crea las aulas del ciclo nuevo con sus rubros, inscribe a los alumnos que continúan, elimina de la base activa a los egresados (con `secure_delete=ON` y `VACUUM`), marca inactivas las aulas del ciclo anterior, actualiza el ciclo/periodos y registra el cierre en la bitácora;
   - copia el archivo nuevo a la carpeta de respaldos (`respaldos/archives/`).
5. Los alumnos que continúan conservan su expediente y su historial. Las aulas del ciclo anterior quedan inactivas y fuera de las listas de grupos, pero su historial no se borra. Los egresados dejan de existir en la base activa (no aparecen en listas, pases de lista, calificaciones ni reportes actuales); su rastro queda solo en el archivo cifrado, en el respaldo previo y en la bitácora.
6. El director completa la organización en **Grupos** (docentes asignados) y **Alumnos** (nuevos ingresos). La asignación de docente se hereda del aula de origen; los nombres de las aulas promovidas se generan automáticamente (por ejemplo `6° A` → `1° A` al cambiar de nivel en CAM) y se desambiguan si hiciera falta.

### Archivo cifrado externo y visor

- Cada cierre con egresados produce un archivo `archives/archivo-<ciclo>-<fecha>-<id>.aulamxarch`, que es una base SQLite/SQLCipher **independiente** con clave aleatoria de 256 bits. La clave se envuelve con la DEK de la instalación (`HKDF-SHA256` + XChaCha20-Poly1305) y se guarda, junto con el nombre y los conteos, en la tabla `archives` de la base activa. El contenido de los expedientes **no** está en la base activa.
- **Visor**: en **Archivo escolar** (director y docentes) se listan los archivos registrados. Al elegir un archivo se consultan los nombres de los egresados; al elegir un alumno, el servidor desenvuelve la clave, abre el `.aulamxarch` en modo solo lectura, devuelve la ficha (datos, calificaciones por periodo, observaciones, asistencias y PCA) y cierra la conexión inmediatamente. Si nadie consulta el visor, el archivo no se abre ni se carga.
- **Disponibilidad**: el visor busca el archivo en `archives/` y, si no está, en la carpeta de respaldos (`<respaldo>/archives/`). Si el archivo no existe, la interfaz lo indica; no se puede reconstruir sin el `.aulamxarch`.
- **Respaldo**: cada respaldo `.aulamx` sigue conteniendo solo la base activa; los archivos de ciclos cerrados se replican en `respaldos/archives/` (sin duplicarlos en cada respaldo). Al llevarse la carpeta de respaldos completa (o al restaurar en otro equipo), hay que incluir también esa subcarpeta. Tras restaurar un respaldo en un equipo nuevo, el visor encuentra los archivos en `backups/archives/`.
- **Privacidad**: el visor es de solo lectura y está limitado a director y docentes; secretaría no tiene acceso. Los egresados no pueden modificarse ni “desarchivarse” desde el visor; para recuperar un expediente a la base activa habría que restaurar el respaldo previo al cierre o desarrollar una importación específica.
- **Límites**: el cierre no se puede deshacer desde la aplicación (salvo restaurar el respaldo `previo_cierre`). El cierre asume que todos los alumnos activos del ciclo están en aulas activas del ciclo actual. Solo se administra un ciclo activo a la vez; los grupos de ciclos anteriores no aparecen en el catálogo normal.

## Red local y HTTPS

- El servidor local escucha en `127.0.0.1:47821` (solo el equipo anfitrión).
- El servidor LAN escucha en la IPv4 local anunciada (no en `0.0.0.0`) en el puerto `47822` con TLS. La dirección se muestra en **Respaldos** (p. ej. `https://192.168.1.32:47822`) junto con la huella SHA-256 del certificado.
- La CA local se descarga desde **Respaldos → Descargar certificado CA** (`/api/tls/ca.pem`). Para evitar advertencias, instálela como autoridad de confianza en cada dispositivo cliente y abra la dirección LAN.
- La base se desbloquea automáticamente cuando un **docente, subdirector(a) o director(a) inicia sesión** con su contraseña, ya sea en el anfitrión o desde un cliente LAN por HTTPS; el evento queda auditado. Secretaría y autoridad no pueden desbloquearla.
- Los clientes LAN usan la misma interfaz servida por el anfitrión. Los reportes se descargan como archivos desde el navegador.
- Si el puerto 47822 está ocupado, la LAN se deshabilita y se registra un aviso; el acceso local sigue funcionando.
- Los clientes de escritorio Tauri y el servidor independiente usan la misma API. La app de escritorio detecta si el servicio `aulamx` ya responde en `127.0.0.1:47821` y se conecta a él; si no existe, arranca el servidor embebido y, si el puerto está ocupado, intenta 47831/47832.

## Reconocimiento facial

- **Modelos**: YuNet `face_detection_yunet_2026may.onnx` (MIT) para detección y 5 puntos faciales; SFace `face_recognition_sface_2021dec.onnx` (Apache 2.0) para embeddings de 128 dimensiones. Embebidos en el binario; no se descargan en tiempo de ejecución.
- **Flujo**: cámara → JPEG (máx. ~960 px) → detección → alineación por similitud con 5 puntos → embedding normalizado → similitud coseno contra plantillas de alumnos activos con consentimiento → coincidencias sobre el umbral. El umbral por defecto es 0.42 (configurable 0.30–0.80; el valor de referencia de SFace es 0.363).
- **Inscripción**: exige exactamente un rostro con puntuación de detección ≥ 0.7; se guardan hasta 3 plantillas por alumno (se reemplazan las más antiguas). Se requiere consentimiento biométrico.
- **Asistencia con cámara**: el docente enciende la cámara; cada ~1.8 s se analiza un fotograma y se muestran las coincidencias. Con “Marcar presentes automáticamente”, las coincidencias pasan a presente con método facial; aun así el docente debe revisar y guardar el pase de lista. Sin esa opción, cada coincidencia se confirma con un botón.
- **Privacidad**: no se guardan fotogramas; se descartan tras la inferencia.
- **Rendimiento**: en CPU, la primera inferencia tarda ~0.5 s; las siguientes rondan decenas de milisegundos para pocos rostros. No se requiere GPU.
- **Limitaciones**: sin detección de vida; la precisión disminuye con mala luz, contraluz, cubrebocas, gorras, rostros muy pequeños o de perfil. Calibre el umbral con su población. En CAM, valore caso por caso si el reconocimiento es pertinente; la asistencia manual siempre está disponible.
- **Cámara en la app de escritorio**: en Linux, WebKitGTK requiere habilitar `enable-media-stream`; el wrapper Tauri lo activa explícitamente y permite el permiso de cámara. En Windows/macOS se usan los permisos del WebView y del sistema. Si la cámara no está disponible, la interfaz muestra un mensaje y permite el registro manual.

## Reportes y tableros

![Calificaciones cualitativas CAM](docs/img/cam-calificaciones.png)

- **Tablero**: cuatro tarjetas de acción (Preparar, Capturar, Revisar, Entregar), matriz de grupos por campo, “A quién falta”, tendencia por campo, asistencia por semana, áreas de oportunidad y lista de alertas. Cambia por periodo y por rol (director: plantel; docente: sus grupos; secretaría no tiene acceso).
- **Analítica del grupo**: resultados por rubro, distribución de niveles o calificaciones, alumnos en riesgo con motivos y acceso al perfil.
- **Perfil del alumno**: promedio o % de logro, asistencia, trayectoria por periodo, observaciones, datos de contacto, PCA editable en CAM y gestión de plantillas faciales.
- **Boletas PDF**: una por alumno, horizontales, con encabezado del plantel, datos del alumno, tabla por campo/disciplina y tres periodos, promedio final y situación, asistencia, observaciones y firmas. En CAM se añade la PCA. Puede incluir todo el grupo o un solo alumno. Con muchas observaciones ocupa varias páginas.
- **Concentrado XLSX**: calificaciones o niveles por alumno y rubro, promedio o % de logro, hoja de observaciones y formatos condicionales básicos.
- **Resumen del grupo PDF**: indicadores, barras por rubro, distribución, alumnos a acompañar y lectura pedagógica.
- **Asistencia PDF/XLSX**: resumen por alumno en un rango de fechas; en Excel incluye matriz diaria P/A/R/J y hoja de sesiones.
- Todos los reportes quedan en el historial y la bitácora.

## Manuales

- [`docs/MANUAL_TECNICO.md`](docs/MANUAL_TECNICO.md): instalación (`.deb`/fuente), asistente inicial, custodia y retos `AMXQ2`/`AMXR2`, respaldos y restauración, red local/TLS, firewall (ufw/firewalld/Windows/macOS), endurecimiento del sistema operativo, lista de verificación y solución de problemas. Incluye capturas de cada configuración.
- [`docs/MANUAL_USUARIO.md`](docs/MANUAL_USUARIO.md): guía de uso diario con capturas para **director(a)**, **subdirector(a)**, **docente**, **secretaría** y **autoridad escolar**: ingreso y activación, panel, grupos, alumnos, asistencia (con margen y doble lectura facial), calificaciones, reportes, respaldos, llave maestra, cierre de ciclo, archivo escolar, actos con testigos mediante aviso emergente, recuperación con códigos, rescate local, coberturas temporales (suplencias), evidencia, constancia imprimible, inicio de turno/ausencia del director y recomendaciones de privacidad.
- [`docs/ATDT_REPOSITORIO_NACIONAL.md`](docs/ATDT_REPOSITORIO_NACIONAL.md): ficha técnica y guía paso a paso para donar/registrar AulaMX en el Repositorio Nacional de Tecnología Pública de la ATDT.

## Pruebas

```bash
# Pruebas unitarias e integración del núcleo (cripto, custodia, catálogo, SQLCipher, respaldos, reportes)
cargo test -p aulamx-core
# Pruebas de seguridad de la API (Host/Origin/CSRF/cabeceras, límites, bloqueo, AMXQ2, respaldo con clave de recuperación, consola de autoridad, testigos, evidencia y códigos)
cargo test -p aulamx-server --test security

# Verificación de compilación de todo el workspace (incluye Tauri y custodia)
cargo check --workspace
```

Las pruebas de integración del núcleo cubren: instalación con custodia, cambio obligatorio de contraseñas, grupos, inscripción, CURP duplicada, baja lógica, asistencia, calificaciones, analítica, PCA, boletas/resúmenes/Excel, respaldo cifrado, restauración en una instalación nueva, exportación abierta, flujos cualitativos de preescolar y CAM y el flujo de secundaria. Además, `tests/cierre_ciclo.rs` cubre el cierre de ciclo: egreso y archivado de alumnos con respaldo `previo_cierre`, archivo `.aulamxarch` cifrado y replicado, reinscripción de quien repite, aulas del ciclo anterior inactivas, consulta del visor, búsqueda literal sin comodines, rechazo de rutas de archivo inválidas y de archivos alterados por huella, permisos privados `0600`/`0700`, rechazo con DEK incorrecta, migración idempotente al reabrir y un caso CAM que promueve de nivel sin archivar.

Tests de regresión adicionales: retos `AMXQ2` autenticados (modos DEK y clave de recuperación, retos falsificados/vencidos rechazados), bloqueo manual/automático de la base, restauración con clave de recuperación, exportación abierta sin `face_templates` ni evidencia/códigos de autoridad, margen facial y validaciones de entrada. `crates/aulamx-core/tests/` suma **26 pruebas** (15 unitarias, 1 de autoridades/dirección, 2 de firmas asíncronas/recuperación/rescate, 1 de coberturas temporales, 2 de cierre/archivo, 3 de integración y 2 de migración/bootstrap) y `crates/aulamx-server/tests/security.rs` suma **10 pruebas** de seguridad de API, incluidas consola aislada, desbloqueo por roles, desbloqueo remoto por login LAN, rescate, firmas por sesión, recuperación con códigos, rechazo, evidencia y coberturas temporales.

`crates/aulamx-server/tests/security.rs` cubre: rechazo de `Host` ajeno, validación de `Origin`, cabeceras de seguridad y `no-store`, límite de cuerpo en login, carga de respaldo mayor a 24 MB permitida solo en su ruta, bloqueo tras 5 intentos fallidos, concesión de llave maestra ligada a la sesión (no se puede responder un reto desde otra sesión, la exportación exige la concesión de esa sesión y el logout la revoca), bloqueo manual/automático, recuperación autenticada con clave de operador, aislamiento de la consola de autoridad, desbloqueo solo por docente/subdirector/director, desbloqueo desde la red local por login HTTPS, y actos de dirección con testigos, evidencia, historial/constancia y activación de códigos.

Durante el desarrollo se verificó además, con la interfaz real en navegador y con la app Tauri en Xvfb:

- Asistencia manual y cierre del pase; persistencia tras recargar.
- Reconocimiento facial con cámara simulada: un fotograma del alumno inscrito se reconoce y se marca presente.
- Captura de calificaciones numéricas y cualitativas, guardado y observaciones.
- Alta y baja de alumnos desde la interfaz.
- Descarga de boletas PDF, asistencia PDF y exportación de base abierta.
- Obtención de llave maestra con la app custodia real y exportación habilitada.
- Configuración inicial completa para un CAM con talleres y captura cualitativa.
- Roles docente y secretaría (navegación y restricciones de acceso).
- Servidor LAN con TLS y login remoto.
- Restauración con la base abierta, con la base bloqueada y sin custodia (usando la sesión actual); un docente desactivado no puede desbloquear la base con su contraseña.
- Paquete `.deb` de escritorio extraído y ejecutado en Xvfb: la app abrió, desbloqueó la base al iniciar sesión y guardó automáticamente una boleta PDF descargada en `~/Descargas/AulaMX`.
- Cierre de ciclo desde la interfaz: vista previa de destinos, ajuste de un alumno (repetir), confirmación, resultado con conteos, consulta de un egresado en el visor del archivo escolar (datos, calificación, observación, asistencia y PCA) y grupo nuevo del ciclo siguiente.
- Auditoría de endurecimiento: navegación real con CSP/COOP/CORP y `no-store`, login y fetch `POST` con `Origin` del mismo origen, rechazo de `POST` sin CSRF, carga de páginas de grupos/alumnos/calificaciones/reportes/cierre/archivo sin errores, y restauración completa de un respaldo con custodia seguida de revocación de la sesión anterior y nuevo login con las credenciales restauradas.
- Segunda ronda: retos `AMXQ2`/`AMXR2` en modos D y P (clave de recuperación) con rechazo de retos sin autenticar o vencidos, bloqueo manual y automático por inactividad, exportación abierta sin plantillas faciales, margen top-2 y doble lectura facial en la interfaz, LAN ligada a la IP local, pruebas de regresión en `crates/aulamx-server/tests/security.rs`, y paquete `.deb` reconstruido con la ayuda actualizada.
- Fase 1 (autoridades y subdirección): flujo completo en navegador real con Playwright/Chromium — asistente con 2 autoridades y códigos, activación de autoridad con códigos de recuperación, alta de testigos/subdirección, ventanas de testigos abiertas recibiendo el popup con evidencia y firmando desde su cuenta, asignación de director y alta de tercera autoridad por solicitudes asíncronas, historial, constancia imprimible verificada en PDF, evidencia, cambio obligatorio del nuevo director, entrega voluntaria sin captura de contraseñas de testigos, rescate local visible y navegación de subdirección sin secciones administrativas; sin errores de consola.
- Fase 1.1: simulación de periodo completo y escenarios de bloqueo de gobernanza; recuperación con código de un solo uso, regeneración de códigos, promoción de subdirección, rechazo/cancelación de solicitudes, rescate local con cero y una autoridad activada y bloqueo con dos autoridades activadas, cubiertos por pruebas de núcleo, API y E2E.
- Coberturas temporales: E2E real con director, maestro de otro plantel, sección separada de coberturas, captura en grupo cubierto, conversión a permanente y retiro de acceso al docente anterior; más pruebas de núcleo y API para solapamientos, vencimiento, finalización, cambio de titular y conversión permanente.
- Autoarranque del servicio: `.deb` con `aulamx.service`, usuario `aulamx`, datos en `/var/lib/aulamx`, migración de datos legados y prueba de API de desbloqueo remoto por login HTTPS en la red local.

## Documentación oficial descargada

Los documentos están en [`docs/sep`](docs/sep/README.md), con fuente, uso y SHA-256:

- Plan de Estudio 2022 (edición digital 2024).
- Acuerdo 10/09/23 de evaluación, acreditación, promoción y certificación.
- Programas sintéticos de las fases 1 a 6 (2024).
- Boletas de evaluación 2025–2026 de preescolar, primaria y secundaria (DGAIR; firma autógrafa y electrónica).
- Guía curricular CAM y Orientaciones generales de educación especial.
- Acuerdo 07/07/26 del calendario escolar 2026–2027.
- Código de buenas prácticas del INAI sobre datos de niñas, niños y adolescentes.

Para regenerar documentos y modelos:

```bash
./scripts/download_docs.sh      # descarga los PDF (omite los existentes)
./scripts/download_models.sh    # descarga modelos; requiere Python 'onnx' para limpiar SFace
python3 scripts/prepare_models.py
```

## Limitaciones conocidas y siguientes pasos

- **Modelos de boleta estatales**: AulaMX genera reportes inspirados en los formatos federales DGAIR 2025–2026; no reproduce los formatos de cada entidad ni firma electrónica/QR oficial. Si su estado o escuela requiere un formato específico, se puede agregar como plantilla de reporte.
- **Ciclo activo único**: el cierre genera el ciclo siguiente y desactiva las aulas anteriores. Los grupos de ciclos pasados no aparecen en el catálogo normal; los expedientes de egresados quedan en el archivo escolar y el historial de los alumnos que continúan permanece en la base, pero no hay una pantalla de “historial por ciclo” para consultarlo. El cierre no se revierte desde la interfaz: para deshacerlo debe restaurarse el respaldo `previo_cierre`.
- **Archivo escolar de solo lectura**: el visor consulta egresados, pero no reimporta expedientes a la base activa ni genera boletas desde el archivo. Los archivos `.aulamxarch` deben viajar junto con la carpeta de respaldos (`respaldos/archives/`).
- **Detección de vida**: no implementada; el reconocimiento es de apoyo y requiere confirmación docente.
- **App móvil nativa**: no incluida; los dispositivos móviles acceden por navegador en la red local con HTTPS.
- **Multiplantel y servidor central**: una instalación administra un plantel y opera completo sin servidor central. La escala probada es de hasta ~500 alumnos y ~20 clientes; SQLite/SQLCipher es adecuado para ese tamaño. La sincronización cifrada multiplantel (paquetes por ciclo, `sync_outbox`, acuses y servidor central solo receptor) y el módulo de constancias de reportes entregados a secretaría son fases futuras aún no implementadas; la app local no depende de ellas.
- **Autenticidad documental y segundo factor de autoridades**: la app no valida la autenticidad de los oficios adjuntos como evidencia y, por ahora, las autoridades usan contraseña convencional sin caducidad, código de activación, códigos personales de recuperación y rescate local controlado, sin biometría ni TOTP. El aviso de firma se envía a todos los testigos elegibles con sesión abierta y firman los dos primeros; no hay invitación selectiva por nombre todavía.
- **Desbloqueo sin credenciales**: el servicio arranca automáticamente tras un reinicio o corte de luz, pero la base permanece bloqueada hasta que una cuenta docente, subdirección o dirección inicie sesión con su contraseña (desde el anfitrión o la red local). No existe auto-desbloqueo sin login; si solo está presente secretaría, la base sigue bloqueada hasta que llegue una cuenta académica.
- **Cámara en entorno de compilación**: no había una webcam física en el entorno de pruebas; el flujo de cámara se verificó con video sintético en Chromium. En Tauri/Linux se habilitó explícitamente `enable-media-stream`; si un equipo no expone cámara o GStreamer no la detecta, AulaMX muestra el error y permite el pase de lista manual.
- **Compilación en Windows/macOS**: el código de plataforma está aislado y Tauri lo soporta, pero los instaladores solo se compilaron y probaron en Linux en este entorno.
- **Respaldo fuera del sitio**: no hay integración con nube (por diseño). Para protección contra robo o incendio, copie periódicamente los `.aulamx` a una USB o NAS que se guarde fuera del aula.
- **Firma electrónica de boletas**: las boletas generadas llevan espacios de firma autógrafa; no sustituyen la boleta oficial emitida por la autoridad educativa.

## Licencia y autoría

Código de AulaMX: **GPL-3.0-or-later**. Autor: **JavierFR** (@MusiCrazyJavier).
Repositorio oficial: https://github.com/MusiCrazyJavier/aulamx

- `LICENSE`: texto completo de GNU GPL v3.
- `NOTICE`: aviso de copyright y condiciones de atribución.
- `AUTHORS`: autor y contacto.
- `THIRD_PARTY_LICENSES.md`: modelos y documentos de terceros.
- `CITATION.cff`: cómo citar el proyecto.

Los modelos YuNet (MIT) y SFace (Apache-2.0) conservan sus licencias en `models/`. La documentación oficial descargada pertenece a la SEP, el DOF y el INAI y se incluye como referencia normativa sin fines de lucro; no está cubierta por GPL.
