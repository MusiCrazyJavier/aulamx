# Manual técnico de instalación, configuración y seguridad en red — AulaMX

**Dirigido a:** personal de soporte técnico, coordinación de informática o el director(a) responsable del equipo anfitrión.

**Alcance:** instalación en Linux (paquete `.deb` o binarios), compilación desde fuente, configuración inicial, custodia de llave maestra, autoridades escolares y subdirección, respaldos, red local, TLS, firewall, endurecimiento del sistema operativo y verificación de seguridad. Al final se incluye una lista de verificación y solución de problemas.

> AulaMX funciona sin internet y **sin depender de un servidor central**. Todo el procesamiento (base cifrada, reconocimiento facial, reportes, actos de autoridad y respaldos) ocurre en el equipo anfitrión y en la red local de la escuela.

---

## 1. Arquitectura y componentes

```text
Equipo anfitrión (Linux recomendado; Windows/macOS compilables)
├─ AulaMX escritorio (Tauri 2 + WebKitGTK/WebView2)
│  └─ ventana → http://127.0.0.1:47821  (solo bucle local, HTTP)
├─ Servidor Rust (aulamx-server)
│  ├─ API /api/* + interfaz React embebida
│  ├─ HTTPS LAN → https://<IP-local>:47822  (TLS con CA propia; ligado a una IP)
│  └─ respaldos automáticos/manuales + bloqueo por inactividad
├─ Núcleo Rust (aulamx-core): SQLCipher, Argon2id, XChaCha20-Poly1305, X25519,
│  custodia, ONNX Runtime local (YuNet + SFace), reportes PDF/XLSX
└─ Datos (0700): aulamx.db*, vault.json, backups/, archives/, tls/, tmp/

Dispositivo de custodia (separado del anfitrión)
└─ aulamx-custodian (CLI): clave X25519 + DEK importadas, cifradas con contraseña maestra
```

- **Puertos**: `47821/TCP` local (127.0.0.1, HTTP) y `47822/TCP` LAN (HTTPS).
- **Archivos sensibles**: base `aulamx.db` (SQLCipher), `vault.json` con envolturas de DEK, respaldos `.aulamx`, archivos escolares `.aulamxarch`, `tls/` con CA y llaves privadas.
- **Roles**: director(a) único titular activo (administración y entrega voluntaria), subdirector(a) (apoyo académico, testigo y desbloqueo; sin administración), docente (grupos propios), secretaría (consulta/inscripción/reportes de asistencia y testigo; inactiva por defecto) y autoridad escolar (1–3 cuentas con consola aislada, sin datos académicos ni llave de la base).
- **Operación local**: la dirección, los actos con testigos, la activación de autoridades, los respaldos, reportes y cierre de ciclo funcionan completos en el plantel. Un servidor central de secretaría, cuando exista, solo recibirá paquetes cifrados y nunca será requisito para operar.
- **Custodia**: la DEK nunca se guarda en claro; la app custodia en otro dispositivo permite recuperarla o autorizar exportación abierta.

---

## 2. Requisitos e instalación

### 2.1 Requisitos del anfitrión (Linux)

- Distribución Debian/Ubuntu o derivada con WebKitGTK 4.1 y GStreamer.
- 4 GB de RAM recomendados (mínimo 2 GB), 1 GB libre en disco para datos/respaldos, CPU x86_64.
- Reloj y zona horaria correctos (los retos de custodia usan el día UTC; se tolera el día anterior).
- Cuenta de usuario dedicada para el aula, sin privilegios de administrador en el uso diario.
- Disco cifrado (LUKS) obligatorio para datos del alumnado.
- `systemd` para el servicio de autoarranque (`aulamx.service`) incluido en el `.deb`.

Dependencias de escritorio en Debian/Ubuntu:

```bash
sudo apt update
sudo apt install -y libwebkit2gtk-4.1-0 libgtk-3-0 \
  gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav
```

Para compilar desde fuente también:

```bash
sudo apt install -y build-essential pkg-config libssl-dev libgtk-3-dev \
  libwebkit2gtk-4.1-dev librsvg2-dev
```

### 2.2 Instalar el paquete `.deb`

El paquete se genera con `make bundle-deb` (compila la interfaz y `aulamx-server`, y ejecuta `cargo tauri build --bundles deb`) y queda en `target/release/bundle/deb/AulaMX_0.1.1_amd64.deb`.

```bash
sha256sum target/release/bundle/deb/AulaMX_0.1.1_amd64.deb
sudo apt install ./target/release/bundle/deb/AulaMX_0.1.1_amd64.deb
systemctl status aulamx.service --no-pager
```

- El `.deb` instala `aulamx` (escritorio) y `aulamx-server` (servicio), y habilita `aulamx.service` de systemd. El servicio arranca automáticamente en cada encendido, incluso sin sesión gráfica, y se reinicia si falla.
- El servicio corre con el usuario de sistema sin privilegios `aulamx` y guarda los datos en `/var/lib/aulamx` (permisos `0700`). La app de escritorio detecta el servicio en `127.0.0.1:47821` y se conecta a él; no abre una segunda instancia ni otro directorio de datos.
- Si detecta exactamente un directorio legado `/home/*/.local/share/mx.aulamx.app/aulamx.db`, el `postinst` migra esos datos a `/var/lib/aulamx` antes de arrancar el servicio. Si hay varios, no migra automáticamente.
- En el primer arranque (sin base configurada), abra `http://127.0.0.1:47821` en el equipo anfitrión o inicie `aulamx` para completar el asistente de configuración inicial; la configuración inicial solo se permite en transporte local.
- Operación del servicio:
  ```bash
  sudo systemctl restart aulamx.service
  sudo systemctl status aulamx.service --no-pager
  journalctl -u aulamx.service -f
  ```
  Si configura una carpeta de respaldos fuera de `/var/lib/aulamx` (por ejemplo una USB), agregue esa ruta a `ReadWritePaths` con `sudo systemctl edit aulamx.service` y dé permisos al usuario `aulamx`.
- En equipos sin systemd o en desarrollo, la app de escritorio sigue arrancando el servidor embebido y guardando en `~/.local/share/mx.aulamx.app`.

### 2.3 Ejecutar sin ventana (servidor / pruebas)

Los binarios de release también se generan sueltos:

```bash
cargo build --release -p aulamx-server -p aulamx-custodian
./target/release/aulamx-server --data-dir /ruta/datos --local-port 47821 --lan-port 47822
# Opciones: --no-lan (solo local), --local-port N, --lan-port N
```

El servidor independiente usa el directorio indicado con `--data-dir` (por defecto `~/.local/share/aulamx`). El servicio del `.deb` usa `/var/lib/aulamx`; la app sin servicio usa `~/.local/share/mx.aulamx.app`. **No mezcle estos directorios** salvo que sepa lo que hace.

### 2.4 Compilar desde fuente y pruebas

```bash
npm install
npm run build

# Pruebas del núcleo: 15 unitarias + 1 de autoridades + 2 de firmas asíncronas/recuperación/rescate + 1 de coberturas temporales + 2 de cierre/archivo + 3 de integración + 2 de migración/bootstrap = 26
cargo test -p aulamx-core
# Pruebas de seguridad de API: 10 (aislamiento, desbloqueo por roles, desbloqueo remoto por login LAN, rescate, firmas por sesión, recuperación, evidencia, rechazo, activación y coberturas temporales)
cargo test -p aulamx-server --test security
# Verificación completa del workspace (Tauri, servidor, custodia, núcleo)
cargo check --workspace

# Paquete Linux (.deb con servidor + unidad systemd)
make bundle-deb
# Binarios de servidor y custodia
cargo build --release -p aulamx-server -p aulamx-custodian
```

El repositorio incluye `.github/workflows/ci.yml` con matriz Linux/Windows/macOS para compilar interfaz, ejecutar las pruebas y generar el `.deb` en Linux. En Windows/macOS debe validarse la compilación nativa antes de distribuir instaladores; Linux es la plataforma probada en este entorno.

### 2.5 Variables de entorno y CLI

| Variable | Uso |
|---|---|
| `AULAMX_DATA_DIR` | Directorio de datos del servidor independiente |
| `RUST_LOG=info` | Verbosidad del registro del servidor |
| `AULAMX_CUSTODIAN_STATE` | Ruta del archivo de custodia |
| `AULAMX_CUSTODIAN_PASSPHRASE` | **Solo automatización/pruebas**: evita el prompt de contraseña maestra |
| `AULAMX_CUSTODIAN_RECOVERY_PIN` | **Solo automatización/pruebas**: evita el prompt de clave de recuperación |

> No configure las variables de custodia en el entorno gráfico cotidiano ni en scripts visibles. En uso real la app custodia pide las contraseñas sin eco.

---

## 3. Configuración inicial guiada

Al primer arranque se muestra el asistente de configuración. Capture y guarde los datos del plantel, el ciclo escolar y los tres periodos.

![Asistente de configuración inicial](img/manual/t01-asistente-inicio.png)
*Figura 1. Pantalla de bienvenida del asistente de configuración inicial.*

![Datos del plantel en el asistente](img/manual/t02-asistente-plantel.png)
*Figura 2. Captura de los datos institucionales del plantel.*

![Modelo educativo del asistente](img/manual/t03-asistente-modelo.png)
*Figura 3. Selección del tipo de plantel (preescolar, primaria, secundaria o CAM) y su modalidad.*

![Calendario y periodos del asistente](img/manual/t04-asistente-calendario.png)
*Figura 4. Ciclo escolar y fechas de los tres periodos de evaluación.*

![Custodia en el asistente](img/manual/t05-asistente-custodia.png)
*Figura 5. Código de inscripción de la custodia. Si aún no tiene custodia puede configurarla después, pero se recomienda hacerlo antes de registrar datos reales.*

![Autoridades en el asistente](img/manual/a01-asistente-autoridades.png)
*Figura 5b. Paso de autoridades escolares: registre de 1 a 3 cuentas con nombre, cargo y usuario. No reciben llave de la base ni acceso al portal académico.*

![Códigos de autoridad al crear la instalación](img/manual/a02-credenciales-autoridad.png)
*Figura 5c. Credenciales iniciales y códigos de activación de autoridades. Los códigos se muestran una sola vez, son de un solo uso y no caducan por tiempo.*

En el paso **Autoridades** registre de 1 a 3 cuentas de autoridad escolar (supervisión, jefatura de sector o función equivalente) con nombre completo, cargo y usuario. Cada una recibe un **código de activación** `AMXA1.…` que se muestra una sola vez; AulaMX solo guarda su SHA-256 en `authority_activations`. La autoridad activa su contraseña desde **Activar cuenta de autoridad escolar** en el inicio de sesión, con la base ya desbloqueada por docente, subdirección o dirección; en ese momento recibe un lote de **cinco códigos de recuperación personales** `AMXRC1.…` (también se muestran una sola vez y se guardan solo como hash en `authority_recovery_codes`). No se crean plantillas biométricas ni TOTP para autoridades.

Al finalizar, AulaMX muestra las **contraseñas iniciales aleatorias** de `director`, `docente` y `secretaria` una sola vez:

- Guárdelas en un lugar seguro y entréguelas en mano.
- El director, docente y secretaría deben cambiar la contraseña en el primer ingreso antes de acceder a cualquier otra función.
- La cuenta de secretaría nace **inactiva**; el director la activa con vigencia cuando corresponda.
- Imprima los **códigos de activación de autoridades** y entréguelos en sobre resellado. Si se extravían, otra autoridad puede regenerarlos con dos testigos desde su consola.
- **Instalaciones existentes anteriores a la Fase 1**: al abrir una base v2, AulaMX la migra idempotentemente a v3 y crea las tablas de autoridades; si aún no hay ninguna cuenta de autoridad, el director verá en **Usuarios** un aviso para registrar la primera desde el equipo anfitrión con dos testigos. Esa vía de alta inicial solo funciona una vez y solo en transporte local.

**Nota técnica:** la instalación crea `vault.json` (`0600`), la base SQLCipher (`0600`) y los directorios privados (`0700`). Si el asistente falla, AulaMX limpia los archivos parciales para permitir reintentar; no borre manualmente `vault.json` de una instalación con datos.

---

## 4. Custodia de llave maestra y protocolo AMXQ2

La custodia es un binario Rust separado que debe ejecutarse en **otro dispositivo** (por ejemplo, una USB o una laptop resguardada por el director).

### 4.1 Inicializar la custodia

En el dispositivo de custodia:

```bash
./aulamx-custodian init
# o con una ruta explícita:
./aulamx-custodian init --state /media/usb/custodia.json
```

- Pide una contraseña maestra (10–256 caracteres) y la confirma.
- El archivo de custodia se guarda con permisos `0600`, escritura atómica y directorio dedicado `~/.local/share/aulamx-custodian` con `0700` (si usa otra ruta, proteja el directorio contenedor).
- Muestra el **código de inscripción** `AMXE1.<huella>.<clave_pública>`.

### 4.2 Inscribir la custodia en AulaMX

1. En el asistente inicial (figura 5) o en **Respaldos → Custodia**, pegue el código `AMXE1…`.
2. AulaMX sella la DEK para la clave pública de custodia y devuelve un **código de importación** `AMXI1…`.
3. En el dispositivo de custodia ejecute:

```bash
./aulamx-custodian import
# (pega el código AMXI1… cuando lo pida)
```

El comando muestra la etiqueta del plantel, el ID de bóveda y la cantidad de instalaciones guardadas. Repita el proceso solo si cambia de custodia o reinstala.

### 4.3 Retos autenticados `AMXQ2` y respuestas `AMXR2`

El protocolo actual usa retos firmados con HMAC-SHA256 para impedir que un tercero fabrique un reto con solo conocer el ID de bóveda:

- **Modo D (operación normal):** el reto `AMXQ2.D.<bóveda>.<datos+HMAC>` se autentica con una clave derivada de la DEK (`HKDF(DEK, vault_id, "aulamx-challenge-auth-v2")`). La custodia tiene la DEK importada y verifica el HMAC y la vigencia antes de responder.
- **Modo P (recuperación de respaldo sin DEK previa):** el reto `AMXQ2.P.…` se autentica con una clave derivada de una **clave de autorización de recuperación** de 10–256 caracteres que el operador captura en la pantalla de restauración de AulaMX y vuelve a teclear en la custodia. La clave no se guarda en la base ni en el respaldo; el HMAC se deriva con Argon2id y un salt ligado al `vault_id`.
- La respuesta es `AMXR2.<día UTC>.<criptograma>`; el AAD incluye el modo, el reto y la bóveda. La custodia rechaza retos vencidos (ventana de tolerancia de 15 minutos) o con HMAC incorrecto.
- La autorización de 24 horas queda ligada a la **sesión concreta** del director y se revoca al cerrar sesión, cambiar contraseña, bloquear la base o reiniciar el servidor.

Procedimiento para la llave maestra de exportación (base abierta):

1. En **Respaldos**, pulse **Obtener llave maestra**. Se genera un reto `AMXQ2.D…`.
2. Cópielo y ejecute en la custodia:

```bash
./aulamx-custodian respond "<RETO AMXQ2…>"
```

3. Pegue la respuesta `AMXR2…` en AulaMX y pulse **Validar y obtener llave**.

![Reto AMXQ2 en el modal de llave maestra](img/manual/t08-llave-maestra-reto.png)
*Figura 6. Modal de obtención de llave maestra con reto AMXQ2 autenticado y campo para la respuesta AMXR2.*

Para **restaurar un respaldo con custodia**:

1. En **Respaldos → Restaurar** (o **Restaurar un respaldo** en la pantalla de inicio), seleccione el archivo `.aulamx`.
2. Escriba una clave de autorización de recuperación (mínimo 10 caracteres) en el campo indicado.
3. Genere el reto `AMXQ2.P…` y cópielo.
4. En la custodia, ejecute `aulamx-custodian respond`. El programa pedirá la misma clave de autorización de recuperación y responderá `AMXR2…` solo si coincide y el reto está vigente.
5. Pegue la respuesta y continúe la validación y aplicación.

![Restauración con clave de autorización de recuperación](img/manual/t14-restaurar-clave-recuperacion.png)
*Figura 7. Restauración de respaldo: el archivo se valida primero y se solicita la clave de autorización de recuperación antes de generar el reto autenticado.*

> **Operación segura de la custodia:** mantenga el archivo de custodia y su contraseña en lugares separados del anfitrión; no responda retos que no haya generado usted mismo en AulaMX; no use la misma clave de recuperación para todo el ciclo escolar; si sospecha pérdida, cambie la custodia/contraseña y revise la bitácora. No hay forma de recuperar la DEK si se pierden custodia y contraseña, salvo que la base siga abierta en el anfitrión y se tenga acceso a su vault/usuarios.

---

## 5. Configuración del plantel y seguridad de la aplicación

El director entra a **Configuración** para ajustar los parámetros del plantel. Las secciones relevantes de seguridad son:

### 5.1 Evaluación, reconocimiento facial y bloqueo automático

![Configuración: evaluación y bienestar](img/manual/t06-config-evaluacion.png)
*Figura 8. Configuración de evaluación, umbral y margen de reconocimiento facial, y bloqueo automático de la base.*

Parámetros recomendados:

- **Umbral facial (`face_threshold`)**: 0,38–0,50 como referencia; valores más altos son más estrictos. Calibre con el plantel y prefiera el pase manual ante dudas.
- **Margen entre 1.º y 2.º alumno (`face_margin`)**: 0,06–0,12 (por defecto 0,08). Si dos alumnos quedan más cerca que este margen, la lectura se descarta como ambigua y no se propone.
- **Doble lectura**: en el pase de lista con marcado automático la interfaz exige dos lecturas consecutivas del mismo alumno; la confirmación docente sigue siendo obligatoria.
- **Bloqueo automático (`auto_lock_minutes`)**: 15 minutos por defecto; rango 5–240, o 0 para desactivarlo. Al cumplirse, el servidor cierra la conexión SQLCipher, borra la DEK de memoria y revoca sesiones, concesiones y retos. Solo docente, subdirector(a) o director pueden desbloquearla al iniciar sesión, ya sea en el equipo anfitrión o desde un navegador de la red local; secretaría y autoridad no. El desbloqueo queda auditado (`base_desbloqueada`) con su origen.
- **Bloqueo manual**: en la barra lateral del equipo anfitrión aparece el botón de candado **Bloquear base ahora** para docente, subdirector(a) o director (la API exige transporte local); también puede usarse antes de dejar el aula.
- **Reconocimiento facial**: desactívelo si el plantel no lo requiere. No incluye detección de vida; use el pase manual como respaldo y no base decisiones disciplinarias en él.

### 5.2 Respaldos y carpeta de destino

![Configuración: respaldos y custodia](img/manual/t07-config-respaldos.png)
*Figura 9. Configuración de respaldos automáticos, retención y carpeta de respaldos.*

- **Respaldo automático diario**: activado por defecto; se crea una copia al día mientras el servidor está abierto y la base desbloqueada.
- **Retención**: 3–365 copias automáticas; los manuales y los previos a restauración/cierre no se eliminan automáticamente.
- **Carpeta de respaldos**: por defecto `<datos>/backups`; el director puede cambiarla desde el **equipo anfitrión** a una USB o NAS local montado (por ejemplo `/media/usb/AulaMX`). La carpeta debe existir o poder crearse y tener espacio.
- **Copias fuera del sitio**: siga la regla 3-2-1 (al menos 3 copias, 2 medios, 1 fuera del aula). Recuerde copiar también la subcarpeta `archives/` que contiene los `.aulamxarch` (el `.aulamx` no incluye esos archivos).
- **Prueba de restauración**: realice una restauración de prueba en un equipo limpio al menos una vez por trimestre; no espere a una emergencia.
- **Exportación abierta**: genera un SQLite **sin cifrar** con los datos del plantel, **sin plantillas biométricas**, **sin evidencia fotográfica de actos de autoridad** y **sin códigos de activación** (se eliminan `face_templates`, `authority_act_documents` y `authority_activations`, y se limpia la huella de evidencia de los actos). Es una operación excepcional local, requiere rol director y llave maestra vigente, queda auditada y el temporal se borra al terminar; guarde el archivo descargado en un medio cifrado y elimínelo cuando termine.

### 5.3 Usuarios y roles

![Usuarios y roles](img/manual/t10-usuarios.png)
*Figura 10. Administración de usuarios: alta, cambio de rol, vigencia de secretaría, restablecimiento de contraseña y desactivación.*

- El director administra las cuentas del portal: docentes, secretaría y subdirector(a). **No** crea ni edita cuentas de autoridad ni otro director; esas operaciones se realizan en la consola aislada de autoridad (o mediante la entrega voluntaria de dirección con dos testigos). Las cuentas de autoridad no aparecen en la lista de usuarios del portal.
- Toda cuenta nueva o con contraseña restablecida debe cambiarla en el primer ingreso.
- Al desactivar o cambiar de rol a un docente/director se invalidan sus sesiones y sus grupos quedan sin responsable hasta reasignarlos. Solo puede existir un subdirector(a) activo y un director(a) activo.
- La secretaría debe activarse con vigencia (`valid_from`/`valid_until`) y no puede desbloquear la base cuando está bloqueada; su acceso se limita a consulta, inscripción, reportes de asistencia y, si está activa y vigente, firmar como testigo.
- El subdirector(a) tiene apoyo académico, puede bloquear manualmente la base en el anfitrión, desbloquearla al iniciar sesión (también desde la red local), firmar como testigo y ser promovido a director(a) por acto de autoridad; no administra usuarios, respaldos, custodia, configuración, cierre de ciclo ni exportación.
- **Entrega voluntaria de dirección**: el director en funciones abre **Usuarios → Entregar dirección**, elige promover a un docente/subdirector(a) activo o crear una cuenta nueva de director(a), agrega evidencia opcional y envía la solicitud. Los testigos la firman desde su propia ventana abierta; cuando hay dos firmas, el director ejecuta el acto. La cuenta anterior queda inhabilitada y su sesión se invalida; el nuevo titular recibe contraseña temporal.
- No comparta la cuenta de director; para tareas administrativas use cuentas individuales.

### 5.4 Bitácora y auditoría

- Los eventos sensibles (login, cambios de contraseña, usuarios, bajas, asistencia, calificaciones, rostros, reportes, respaldos, restauración, llave maestra, bloqueo manual/automático) se guardan en `audit_log` dentro de la base cifrada.
- El director puede consultar la bitácora reciente desde la interfaz/API; para auditoría forense exporte con llave maestra (copia abierta) o revise los respaldos.
- Revise periódicamente accesos fallidos, cambios de rol, exportaciones abiertas, restauraciones y consultas de evidencia de actos de autoridad.

### 5.5 Autoridades escolares, subdirección, firmas por sesión y rescate

![Consola aislada de autoridad](img/manual/a04-consola-autoridad.png)
*Figura 14b. Consola aislada de autoridad escolar. Solo las cuentas de autoridad acceden a ella; no muestra datos académicos y no puede desbloquear la base.*

**Modelo de datos (esquema v5):**

- `users.rol` admite `director`, `subdirector`, `docente`, `secretaria` y `autoridad`. `SCHEMA_VERSION = 5`; `init_schema` crea las tablas nuevas; `migrate_users_roles` reconstruye `users` en bases v2 y las bases v3/v4 migran agregando las tablas nuevas (`authority_recovery_codes`, `authority_sign_requests`, `authority_sign_signatures`, `classroom_coverages`) sin perder información.
- `classroom_coverages`: coberturas temporales de grupo (suplencias). Detalle en la sección 5.6.
- `authority_profiles(user_id, cargo, created_at)`: cargo de la autoridad.
- `authority_activations(user_id, code_hash, created_at, created_by)`: código de activación pendiente; solo se guarda SHA-256 y se elimina al activarse. No tiene columna de caducidad.
- `authority_recovery_codes(id, user_id, code_hash, created_at, used_at)`: cinco códigos personales de un solo uso por autoridad; solo hashes SHA-256. Se generan al activar, al usar una recuperación (lote nuevo) o al regenerarlos la propia autoridad. La exportación abierta los elimina.
- `authority_acts`: acta inmutable del acto con tipo (`asignar_director`, `restituir_director`, `entrega_director`, `alta_autoridad`, `cese_autoridad`, `reactivar_autoridad`, `codigo_autoridad`, `rescate_autoridad`), fechas, autor, objetivo, `detalle_json`, `result_json`, motivo/referencia/resguardo opcionales, dos testigos con usuario/rol/fecha de firma y `evidence_sha256`.
- `authority_act_documents(act_id, mime, blob, sha256)`: evidencia opcional normalizada a JPEG (máx. 1600 px de lado, entrada 8 MB, 10 000 px y 40 MP máx. antes de decodificar). No hay endpoint de modificación/borrado; permanece cifrada en la base.
- `authority_sign_requests`: solicitudes de acto creadas por autoridad o director con `kind` (`director`, `authority`, `rescue`), `action`, estado (`pendiente`, `firmada`, `ejecutando`, `ejecutada`, `rechazada`, `cancelada`, `expirada`), `local_origin`, actor, objetivo, `payload_json`, `common_json`, evidencia opcional (blob/JPEG/SHA-256), fechas y vencimiento a 24 h. La evidencia se elimina de la solicitud al ejecutar, rechazar, cancelar o expirar.
- `authority_sign_signatures`: firmas o rechazos por solicitud y testigo (único por solicitud+usuario), con usuario, rol, decisión, motivo y fecha/hora. No se almacena ninguna contraseña de testigo.

**Cuentas de autoridad, recuperación y rescate:**

- Se crean 1–3 en `POST /api/setup` (`authorities`) o mediante rescate/consola. Máximo 3 activas. No se borran físicamente: cese (`activo=0`, limpia códigos), reactivación con código nuevo y regeneración de código; una autoridad no puede cesar/reactivar/regenerarse a sí misma; el alta de otra requiere dos testigos.
- Las cuentas de autoridad **no tienen envoltura de DEK** en `vault.json`, no pueden desbloquear la base y `require_user` rechaza su acceso a las rutas del portal general. Su login solo funciona con la base ya abierta/desbloqueada. `verify_vault_matches_db` excluye `rol='autoridad'`.
- La contraseña se define al activar (`POST /api/authority/activate`, sin sesión, base abierta) con política de 10–256 caracteres, letra y número; `must_change_password=0`, sin vigencia ni caducidad forzada. La respuesta entrega cinco códigos de recuperación una sola vez. No se usan biometría ni TOTP.
- **Recuperación personal**: `POST /api/authority/recover` permite restablecer la contraseña con usuario + código `AMXRC1.…` de un solo uso; valida el hash en tiempo constante, actualiza la contraseña, invalida todas las sesiones de esa autoridad, reemplaza el lote de códigos y devuelve cinco nuevos. `POST /api/authority/recovery-codes` permite a la autoridad autenticada regenerar su lote confirmando su contraseña actual.
- **Rescate local de emergencia (break-glass)**: cuando hay **cero o una autoridad activada**, el director autenticado en el **equipo anfitrión** (transporte local) puede crear una solicitud `rescue` firmada por dos testigos activos. Si hay cero activadas puede regenerar el código de una cuenta existente o crear una nueva si hay cupo; si hay una activada, solo puede regenerar el código de esa misma autoridad (no crear ni tocar cuentas pendientes). Con dos o más autoridades activadas el endpoint devuelve `403` y debe intervenir otra autoridad. El resultado es un código de activación nuevo, se audita y la sesión de la autoridad rescatada se invalida al ejecutar.
- Las sesiones y concesiones de una cuenta cesada, con código regenerado o recuperada se invalidan; al activar/reactivar se sustituye el código y el anterior queda inválido.

**Firmas asíncronas desde la sesión de los testigos:**

- El flujo ya **no acepta contraseñas de testigos** en la petición del actor. `POST /api/authority/sign-requests/director` y `/authority` (y `/rescue` solo local) validan la estructura del acto, normalizan la evidencia y crean una solicitud con vencimiento de 24 h.
- `GET /api/authority/sign-requests/pending` devuelve los avisos al testigo autenticado (rol docente, secretaría o subdirección, activo, vigente, sin contraseña temporal pendiente). Excluye solicitudes donde es actor o persona designada, las ya firmadas por él y las que ya no están pendientes. El sondeo de la SPA es cada 2.5 s y muestra un popup con datos y evidencia.
- `POST /api/authority/sign-requests/{id}/sign` exige la sesión del testigo y **su contraseña actual** (verificada contra su hash Argon2id en su propia petición). Se ejecuta transaccionalmente (`BEGIN IMMEDIATE`) para impedir más de dos firmas; si se rechaza, la solicitud queda `rechazada` y no puede ejecutarse. La firma queda con usuario, rol, fecha/hora y motivo de rechazo; nunca se guarda la contraseña.
- `POST /api/authority/sign-requests/{id}/execute` solo puede invocarlo el actor que creó la solicitud. Revalida que las dos firmas correspondan a cuentas activas/vigentes, con el mismo rol vigente, elegibles, distintas entre sí, del actor y del objetivo; revalida el objetivo del acto y ejecuta el núcleo con las dos firmas ya validadas. Si el objetivo cambió o falla la ejecución, la solicitud vuelve a `firmada` con el error visible y el actor puede reintentar o cancelar.
- `POST /api/authority/sign-requests/{id}/cancel` solo lo usa el actor; `GET /api/authority/sign-requests/{id}/evidence` solo actor o testigo elegible y registra `solicitud_evidencia_consultada`. `GET /api/authority/sign-requests/mine` lista las solicitudes propias para ejecutar/cancelar en la consola o en Usuarios.
- Los actos con dirección pueden promover a un **docente o subdirector(a) activo**; el director(a) en funciones solo puede entregar (`promover`/`crear`) y la autoridad puede asignar, restituir o crear. Al ejecutar se inhabilita a los directores activos anteriores, se actualiza el vault con la contraseña temporal y se invalidan las sesiones del saliente y del nuevo titular. Los grupos del docente/subdirector promovido quedan sin responsable.
- **Endpoints nuevos**: `POST /api/authority/activate`, `POST /api/authority/recover`, `POST /api/authority/recovery-codes`, `GET /api/authority/status`, `GET /api/authority/staff`, `GET /api/authority/rescue/candidates`, `POST /api/authority/sign-requests/director`, `/authority`, `/rescue`, `GET /api/authority/sign-requests/mine`, `/pending`, `POST /api/authority/sign-requests/{id}/sign`, `/execute`, `/cancel`, `GET /api/authority/sign-requests/{id}/evidence`, `GET /api/authority/acts`, `GET /api/authority/acts/{id}/evidence`; además `GET /api/teachers` para subdirección. El endpoint síncrono antiguo que recibía contraseñas de testigos fue retirado de la API.
- La consola React (`src/pages/AuthorityConsole.tsx`) queda aislada del `Shell` para `rol='autoridad'`; ofrece Dirección, Autoridades, Actos y Solicitudes, constancia imprimible con CSS `@media print` (solo el documento) y cambio de contraseña/recuperación. El portal monta `WitnessPopupHost` para recibir y firmar solicitudes.
- **Pruebas cubiertas**: `tests/authority.rs`, `tests/authority_async.rs` (firmas por sesión, rechazo, cancelación, evidencia, recuperación, exportación sin secretos, rescate en los dos supuestos, promoción de subdirección), `tests/migration_bootstrap.rs` y las pruebas de seguridad del servidor (`firmas_por_sesion_rescate_recuperacion_y_promocion_de_subdireccion_api`, `consola_autoridad_aislada_y_desbloqueo_por_roles`, `desbloqueo_remoto_por_login_en_red_local` y `coberturas_temporales_api_y_conversion_permanente`).

### 5.6 Coberturas temporales de grupo (suplencias)

Un grupo conserva siempre su **docente oficial** (`classrooms.teacher_id`). Una cobertura temporal permite que otra cuenta académica vea y capture en ese grupo sin cambiar al titular ni fusionar alumnos. Sirve para docentes enfermos, personal de dirección que cubre o maestros de otro plantel (dados de alta como cuenta `docente`, sin grupos oficiales propios en este plantel).

**Modelo de datos (`classroom_coverages`):**

- `id`, `classroom_id`, `official_teacher_id` (instantánea del titular al crear), `substitute_user_id`, `start_date`, `end_date` (nula = hasta nuevo aviso), `motivo`, `created_by`/`created_by_username`/`created_at`, `ended_at`, `ended_by`/`ended_by_username`, `end_reason`, `converted_permanent`.
- `estado` se calcula: `activa` (sin fin efectivo y fecha actual dentro del rango), `programada` (inicia después), `vencida` (fin anterior a hoy sin cerrar), `finalizada` (cerrada manualmente) o `convertida` (asignación permanente).
- El sustituto debe ser una cuenta activa/vigente con rol `docente`, `subdirector` o `director`, distinta del docente oficial. No se permiten coberturas solapadas vigentes o programadas para el mismo grupo (`409`).
- Hoy no hay contraseña del sustituto involucrada: solo se guarda su `user_id`.

**Permisos y acceso efectivo:**

- Solo **dirección o subdirección** (`require_academic_lead`) crean, finalizan o convierten coberturas. El docente oficial y quien tenga cobertura en ese grupo pueden consultar el historial (`GET /api/classrooms/{id}/coverages`); otros docentes no.
- `can_view_classroom`/`can_manage_classroom` consideran `teacher_id` o una **cobertura activa hoy** (`coverage_substitute_id`). Como todas las operaciones académicas cargan el grupo con `get_classroom`, el sustituto puede asistencia, calificaciones, observaciones, PCA, alumnos y reportes del grupo cubierto; `list_classrooms` para docentes incluye sus grupos oficiales y los cubiertos.
- El docente oficial **conserva** su acceso mientras dura la cobertura (no se le bloquea la cuenta automáticamente). Al finalizar o vencer la cobertura, el sustituto pierde acceso al grupo; si se reincorpora antes, dirección finaliza la cobertura.
- La interfaz separa **“Mis grupos oficiales”** y **“Coberturas temporales”** para el docente sustituto y etiqueta el grupo en los selectores de Asistencia, Alumnos, Calificaciones, Reportes y perfil (`classroomDisplayName`). Los alumnos nunca se copian ni se mezclan entre grupos.
- Todos los registros académicos siguen perteneciendo al grupo/alumno/periodo: `attendance_sessions.creado_por`, `attendance_records.registrado_por`, `grades.actualizado_por`, `student_pca.updated_by` y la auditoría identifican al usuario que capturó durante la cobertura. El docente oficial ve lo capturado al volver.

**Operaciones y auditoría:**

- `GET /api/classrooms/{id}/coverages`, `POST /api/classrooms/{id}/coverages` (`substitute_user_id`, `start_date`, `end_date?`, `motivo`), `POST /api/coverages/{id}/end` y `POST /api/coverages/{id}/permanent`.
- **Finalizar** (`end`): cierre anticipado; solo si no está ya cerrada/convertida. Motivo opcional; por defecto “Finalizada por dirección”. Auditoría `cobertura_finalizada`.
- **Hacer permanente** (`permanent`): solo para una cobertura activa (iniciada y no vencida). Cambia `classrooms.teacher_id` al sustituto, marca `converted_permanent=1`, cierra la cobertura y cualquier otra abierta del grupo; auditoría `cobertura_permanente` con docente anterior y nuevo. El sustituto conserva el rol que tenga (`docente`, `subdirector` o `director`).
- **Cambios al grupo**: si `update_classroom` cambia `teacher_id` o desactiva el grupo, cierra las coberturas abiertas con motivo “Cambio de docente oficial”/“Grupo desactivado”. El cierre de ciclo cierra las coberturas abiertas de los grupos del ciclo que queda inactivo (`Cierre de ciclo`).
- **Docente de otro plantel**: se da de alta en **Usuarios** como rol `docente` (con contraseña temporal que debe cambiar en su primer ingreso) y aparece como candidato a cobertura aunque no tenga grupos oficiales; al finalizar la cobertura no ve ningún grupo.
- **Pruebas**: `crates/aulamx-core/tests/coverage.rs` (acceso separado, captura de asistencia/calificaciones con trazabilidad del sustituto, solapamientos, programada, finalización, cobertura de subdirección y conversión permanente, cierre al cambiar docente oficial) y prueba de API `coberturas_temporales_api_y_conversion_permanente`; E2E real con director, docente de otro plantel y cambio permanente (`docs/img/manual/c01…c05`).

---

## 6. Respaldos, restauración y cierre de ciclo

### 6.1 Respaldos cifrados y red local

![Respaldos y red local](img/manual/u09-respaldos.png)
*Figura 11. Pantalla de Respaldos: estado de custodia, acceso en red local/TLS, lista de copias cifradas y panel de llave maestra.*

![Tarjeta de acceso en la red local y certificado](img/manual/t09-red-local.png)
*Figura 12. Dirección LAN, huella SHA-256 del certificado del servidor y descarga del certificado de CA local.*

- Los respaldos `.aulamx` usan una clave aleatoria envuelta con la DEK y un encabezado autenticado; no contienen texto claro de la base.
- La restauración verifica sobre, SHA-256, integridad SQLCipher, esquema, vault y conteos; re-cifra la copia con la DEK destino, aparta los archivos anteriores y revierte base/vault si algo falla. Al aplicar se revocan todas las sesiones.
- Restaurar con la base bloqueada deja la base abierta tras aplicar; el siguiente paso es iniciar sesión con las credenciales del respaldo.
- **Cierre de ciclo:** antes de modificar la base crea un respaldo `previo_cierre`; genera aulas e inscripciones del ciclo siguiente; archiva egresados en `.aulamxarch` (SQLCipher independiente con clave envuelta por la DEK) y copia el archivo a `respaldos/archives/`. El archivo se reabre y verifica antes de borrar egresados de la base activa. Vea la figura 13.

![Cierre de ciclo](img/manual/t11-cierre-ciclo.png)
*Figura 13. Asistente de cierre de ciclo: vista previa por grupo con destino sugerido por alumno y resumen de egresados a archivar.*

![Archivo escolar](img/manual/t12-archivo-escolar.png)
*Figura 14. Visor de archivo escolar (solo director y docentes). El archivo cifrado se abre bajo demanda en solo lectura y se cierra al terminar.*

---

## 7. Red local, TLS y firewall

### 7.1 Direccionamiento y exposición

- El servidor local escucha solo en `127.0.0.1:47821` (HTTP, para la ventana de la app y el equipo anfitrión).
- El servidor LAN escucha en **la IPv4 local anunciada** (no en `0.0.0.0`) en el puerto `47822` con TLS propio. Si el equipo tiene varias interfaces, verifique en **Respaldos → Acceso en la red local** cuál IP se está usando.
- Asigne una **IP fija** o reserva DHCP al anfitrión para que la URL LAN no cambie. Si cambia de red/IP, reinicie el servicio (`sudo systemctl restart aulamx.service`) o AulaMX si no usa el servicio, para regenerar el certificado con los SAN actuales.
- La URL LAN se muestra en la figura 12; los clientes deben estar en la misma red escolar y usar `https://<IP>:47822`.

### 7.2 Instalar y verificar el certificado de CA local

Descargue `aulamx-ca.pem` desde la tarjeta de red local (figura 12) y compruebe que la huella SHA-256 del certificado del servidor coincida con la mostrada en AulaMX.

- **Debian/Ubuntu (sistema):**
  ```bash
  sudo cp aulamx-ca.pem /usr/local/share/ca-certificates/aulamx-ca.crt
  sudo update-ca-certificates
  ```
- **Windows (cuenta de usuario):**
  ```powershell
  certutil -addstore -user Root aulamx-ca.pem
  ```
- **macOS:**
  ```bash
  sudo security add-trusted-cert -d -r trustRoot \
    -k /Library/Keychains/System.keychain aulamx-ca.pem
  ```
- En navegadores propios (Chrome/Firefox) importe el certificado como autoridad de confianza si no usan el almacén del sistema.

> AulaMX no expone HTTP en la LAN; no cambie la URL a `http://` ni desactive TLS. El puerto `47821` nunca debe publicarse fuera del bucle local.

### 7.3 Firewall del anfitrión

El servidor se liga a una IP local, pero el firewall debe limitar además el puerto `47822` a la subred de la escuela.

**Ubuntu/Debian con `ufw`:**

```bash
sudo ufw default deny incoming
sudo ufw default allow outgoing
# Permita administración remota solo si la necesita (ejemplo SSH)
sudo ufw allow from 192.168.1.0/24 to any port 22 proto tcp
# AulaMX LAN solo desde la subred escolar
sudo ufw allow from 192.168.1.0/24 to any port 47822 proto tcp
sudo ufw enable
sudo ufw status verbose
```

**Fedora/RHEL con `firewalld`:**

```bash
sudo firewall-cmd --permanent --add-rich-rule='rule family="ipv4" source address="192.168.1.0/24" port port="47822" protocol="tcp" accept'
sudo firewall-cmd --reload
sudo firewall-cmd --list-all
```

**Windows Defender Firewall (PowerShell como administrador):**

```powershell
New-NetFirewallRule -DisplayName "AulaMX LAN" -Direction Inbound `
  -Protocol TCP -LocalPort 47822 -RemoteAddress 192.168.1.0/24 `
  -Action Allow -Profile Private
# Asegure que la red escolar esté marcada como Privada, no Pública
Get-NetConnectionProfile
```

**macOS:** use Configuración del Sistema → Red → Firewall (activado) y una regla para permitir conexiones entrantes solo en la interfaz/red escolar; si usa `pf`, limite el puerto 47822 a la subred escolar en un ancla.

> Ajuste `192.168.1.0/24` a la subred real de la escuela. No permita `Any`/`0.0.0.0/0` y no configure reenvío de puertos (NAT/port forwarding) desde internet hacia `47821` ni `47822`.

### 7.4 Buenas prácticas de la red escolar

- Red Wi-Fi/SSID **exclusiva para la escuela** con WPA2/WPA3 robusto, distinta de la red de invitados; idealmente VLAN segmentada.
- Desactive WPS y funciones de administración remota innecesarias del router.
- No exponga AulaMX en redes públicas, cafeterías o invitados.
- Si el punto de acceso usa *client isolation*, permita la comunicación de los clientes escolares con la IP del anfitrión o conecte el anfitrión por Ethernet.
- Considere reservar la IP del anfitrión por DHCP y documentarla.
- Mantenga el firmware del router/AP actualizado y la contraseña administrativa en resguardo.
- AulaMX valida `Host`, `Origin`, `Sec-Fetch-Site` y exige el encabezado CSRF `X-Requested-With`; no agregue proxies inversos que modifiquen `Host`/`Origin` sin entender estas comprobaciones.
- No hay acceso a internet en tiempo de ejecución; si la escuela necesita actualizaciones, descargue los instaladores en otro equipo y verifíquelos por SHA-256/firma antes de instalar.
- Custodie los códigos de activación y recuperación impresos en sobre resellado, y separe la custodia de llave maestra de los respaldos. Con firmas por sesión, cada testigo teclea su propia contraseña en su propio dispositivo; nunca comparta su contraseña ni la capture en el equipo del actor.

### 7.5 Ubicación física y sistema operativo

- Active **cifrado de disco** (LUKS/BitLocker/FileVault) y contraseña de firmware/UEFI; deshabilite arranque USB si no se usa para recuperación.
- Use una cuenta de escritorio sin privilegios de administrador para el aula; los administradores solo para mantenimiento.
- Bloqueo automático de pantalla corto (1–5 minutos), protector de pantalla con contraseña y bloqueo físico del equipo.
- Actualizaciones de seguridad del sistema operativo y antivirus/EDR activos; limite aplicaciones instaladas.
- No comparta la sesión ni deje la app desbloqueada sin supervisión; use **Bloquear base ahora** o espere el bloqueo automático.
- Al terminar el ciclo o cambiar de equipo, conserve los respaldos `.aulamx` y la carpeta `archives/`, la custodia fuera del anfitrión y la documentación de configuración.

---

## 8. Operación, mantenimiento y verificación

### 8.1 Rutina semanal/mensual

- Revisar que el respaldo diario se esté creando (Respaldos → tabla de copias) y copiarlo a USB/NAS fuera del equipo.
- Verificar que la custodia y su contraseña estén disponibles y en lugar separado.
- Revisar la bitácora de accesos fallidos, exportaciones y restauraciones.
- Probar un reto de llave maestra AMXQ2 y una restauración de prueba en un equipo o carpeta limpia.
- Confirmar que el firewall sigue limitando 47822 a la subred escolar y que la IP del anfitrión no cambió.
- Revisar usuarios activos, vigencias de secretaría, subdirector(a) activo, grupos sin docente, cuentas de autoridad activas, códigos pendientes y disponibilidad de al menos dos testigos activos.
- Revisar el historial de actos de autoridad, evidencias consultadas y que las constancias entregadas correspondan a actos registrados.

### 8.1.1 Inicio de turno, reinicio del equipo y ausencia del director

- **Arranque automático**: el paquete `.deb` instala y habilita `aulamx.service`; tras un corte de luz o reinicio el servidor vuelve a estar disponible en la red local sin intervención humana y sin sesión gráfica iniciada. La base arranca siempre **bloqueada** (la DEK no está en memoria ni en disco en claro).
- **Desbloqueo inmediato por login (anfitrión o red local)**: el primer inicio de sesión de un docente, subdirector(a) o director(a) activo con su contraseña desenvuelve la DEK, abre la base y la deja disponible para todos al instante. Funciona desde el equipo anfitrión y también desde cualquier navegador de la red local por HTTPS; el evento se audita (`base_desbloqueada`) indicando si el origen fue el anfitrión o la red local. Secretaría y autoridad no pueden desbloquear. Si el director falta, la operación académica puede continuar si al menos un docente o subdirector(a) inicia sesión; las tareas exclusivas de dirección pueden esperar o cubrirse con un acto de autoridad/entrega.
- **Bloqueo automático**: con `auto_lock_minutes > 0` (15 por defecto) la base se vuelve a bloquear tras ese tiempo sin actividad autenticada, aunque el equipo siga encendido. El siguiente inicio de sesión académico la desbloquea de nuevo; no hay auto-desbloqueo sin credenciales.
- **Recomendación operativa**: mantenga al menos un subdirector(a) o docente con contraseña cambiada y disponible al inicio del turno. Si el director se ausenta varios días, la autoridad escolar puede asignar/restituir dirección con dos testigos. La configuración inicial y la restauración con la base bloqueada requieren presencia en el anfitrión.

### 8.2 Antes de actualizar AulaMX

1. Cree un respaldo manual y copie también `archives/` y el archivo de custodia (ya cifrado). Los respaldos cifrados `.aulamx` incluyen las actas, evidencias fotográficas y códigos hash de autoridades (la exportación abierta no incluye evidencias ni códigos de activación).
2. Verifique el SHA-256/firma del instalador nuevo.
3. Instale en un equipo de prueba y valide restauración antes de reemplazar el anfitrión real.
4. Mantenga el binario anterior hasta confirmar el funcionamiento.

### 8.3 Lista de verificación de endurecimiento

- [ ] Disco cifrado y firmware con contraseña; arranque USB controlado.
- [ ] Cuenta diaria sin privilegios; bloqueo de pantalla automático.
- [ ] Director/docente cambiaron contraseñas iniciales; secretaría activa solo con vigencia; subdirector(a) designado si aplica.
- [ ] 1–3 cuentas de autoridad creadas, códigos impresos en sobre resellado y activados; códigos de recuperación personales guardados por cada autoridad; al menos dos testigos activos disponibles (recomendado pool de 3); firmas por popup, actos y constancias probados; rescate local probado solo en simulacro.
- [ ] Procedimiento de coberturas temporal definido: quién asigna, cómo se registra en Grupos → Cobertura, cómo se finaliza o convierte en permanente y cómo se da de alta a un maestro de otro plantel si se requiere.
- [ ] Custodia creada en otro dispositivo; contraseña maestra y archivo resguardados por separado.
- [ ] Código de importación de custodia importado y llave maestra AMXQ2 probada.
- [ ] Respaldo `backups/` fuera del equipo; subcarpeta `archives/` incluida cuando existan cierres.
- [ ] Restauración de prueba exitosa (modo abierto o bloqueado, con clave de recuperación si aplica).
- [ ] `systemctl status aulamx.service` activo y habilitado; comprobado que tras reiniciar el equipo el servicio vuelve a estar disponible con la base bloqueada.
- [ ] Bloqueo automático configurado (15 min recomendado) y botón de bloqueo manual identificado; definido quién inicia sesión al inicio del turno (puede ser a distancia en la red local) y proceso si falta el director.
- [ ] Firewall permite 47822 solo desde la subred escolar; sin reenvío de puertos a internet.
- [ ] Red escolar separada de invitados; WPA2/WPA3; IP fija/reservada; certificado CA instalado en clientes.
- [ ] Exportación abierta usada solo con autorización; sin plantillas biométricas, evidencias de actos ni códigos de activación; archivos descargados eliminados tras su uso.
- [ ] Revisión periódica de bitácora y usuarios.

---

## 9. Solución de problemas

| Síntoma | Causa probable | Acción |
|---|---|---|
| “La base está bloqueada” en clientes LAN | El equipo se reinició o la base se bloqueó por inactividad/manual | Cualquier docente, subdirector(a) o director(a) activo inicia sesión con su contraseña (desde su navegador LAN o el anfitrión) y la base se desbloquea; secretaría y autoridad no pueden |
| El servicio no responde tras reiniciar el equipo | `aulamx.service` falló o no está habilitado | `systemctl status aulamx.service --no-pager` y `journalctl -u aulamx.service -n 100`; `sudo systemctl enable --now aulamx.service`; verifique que el puerto 47821/47822 esté libre |
| Una autoridad no puede iniciar sesión ni activarse | La base está bloqueada: la autoridad no tiene envoltura de DEK | Pida a un docente, subdirector(a) o director(a) que inicie sesión (anfitrión o red local) para desbloquear; después la autoridad inicia sesión o activa su código |
| “Se requieren dos testigos activos” o testigo rechazado | No hay dos cuentas activas distintas de docente/secretaría/subdirección con sesión abierta, tienen contraseña temporal sin cambiar, están fuera de vigencia, son la autoridad/objetivo o la solicitud fue rechazada/expirada | Active o cree cuentas de apoyo, haga que cambien su contraseña temporal, verifique vigencia y que al menos dos testigos distintos de la autoridad y de la persona designada tengan su sesión abierta; si hubo rechazo o expiró, cree una solicitud nueva |
| El código de activación ya no funciona | Ya se usó (un solo uso), fue regenerado, la cuenta fue cesada o se ejecutó un rescate | Otra autoridad genera un nuevo código con dos testigos desde **Autoridades → Nuevo código**; si no hay ninguna autoridad activada o la única no puede entrar, use **Usuarios → Rescate local** en el anfitrión con dos testigos. El código no caduca por tiempo pero sí se invalida al usarse o regenerarse |
| El testigo no recibe el aviso emergente | No tiene sesión abierta en la escuela, está en otro dispositivo sin conexión, su cuenta está inactiva/fuera de vigencia, tiene contraseña temporal pendiente, es el actor/objetivo o la solicitud ya fue firmada/rechazada/cancelada/expirada | Abra su sesión en un navegador/dispositivo de la red local, cambie su contraseña temporal, verifique rol/vigencia y que la solicitud siga pendiente (vence en 24 h); puede consultarse en **Solicitudes** |
| No aparece la opción de rescate local | Hay dos o más autoridades activadas, no está en el equipo anfitrión o no inició sesión como director | Use la consola de autoridad con otra autoridad; el rescate local solo aplica con 0 o 1 autoridad activada y transporte local |
| Un docente no ve un grupo que debe cubrir | La cobertura no está activa hoy (fecha futura/vencida), fue finalizada, la cuenta no es docente/subdirección/dirección o hay solapamiento rechazado | Revise **Grupos → Cobertura** del grupo; ajuste fechas o cree una cobertura activa; el sustituto debe iniciar sesión con su propia cuenta |
| Un maestro de otro plantel no aparece como candidato a cobertura | No tiene cuenta en este plantel o su cuenta está inactiva / su rol no es docente, subdirección o dirección | Créelo en **Usuarios** con rol Docente, entréguele su contraseña temporal para que la cambie y luego asígnelo en la cobertura; no comparta cuentas |
| El sustituto perdió acceso antes de tiempo | Terminó la fecha de fin, dirección finalizó la cobertura o se cambió el docente oficial | Cree una nueva cobertura o amplíe con una nueva; si es definitivo use **Hacer permanente** mientras esté activa |
| No se puede asignar, restituir, cesar o regenerar | Es la última autoridad activada, intenta operar su propia cuenta o ya hay 3 autoridades activas | Otra autoridad debe firmar; active o cree otra antes de cesar/regenerar; cese una cuenta antes de crear otra |
| La evidencia fotográfica no se adjunta | Archivo no es imagen, excede 20 MB en cliente/8 MB tras procesar o formato no soportado | Use JPG, PNG o WebP; reduzca la foto (la interfaz ya redimensiona a 1600 px), recorte o escanee de nuevo |
| El director no puede editar una cuenta de autoridad ni aparece en Usuarios | Las cuentas de autoridad están protegidas y viven en la consola aislada; los directores anteriores también están protegidos | Gestione autoridades en su consola con dos testigos; restituya o reemplace directores desde la consola de autoridad o mediante entrega voluntaria |
| No hay URL LAN / no aparece la tarjeta de red | Sin IPv4 local o puerto 47822 ocupado | Conecte el equipo a la red escolar, revise `ip addr`, libere el puerto y reinicie AulaMX |
| Error de certificado en navegador | CA local no instalada o IP cambió | Descargue `aulamx-ca.pem` del anfitrión, instálelo como autoridad de confianza y verifique la huella |
| La custodia rechaza el reto | Reto vencido (>10–15 min), clave de recuperación incorrecta o reto de otra bóveda | Genere un reto nuevo; verifique que la clave de recuperación sea idéntica en AulaMX y custodia |
| No se puede restaurar un respaldo sin custodia | Respaldo sin bloque de custodia y base bloqueada/diferente | Use un respaldo con custodia o restaure con la base abierta en la misma instalación |
| La cuenta se bloqueó por intentos fallidos | 5 intentos fallidos (bloqueo 5 min) o límite global | Espere 5 minutos; revise que no haya un tercero intentando acceder; use la contraseña correcta |
| Respaldo automático no aparece | `backup_auto` desactivado, base bloqueada, carpeta sin permisos | Revise Configuración → Respaldos; desbloquee la base; verifique la ruta y espacio |
| El grupo no muestra alumnos en reportes | Grupo sin alumnos activos o ciclo cerrado | Inscriba/active alumnos en un grupo del ciclo vigente; los egresados están en Archivo escolar |

Para diagnóstico, revise el log del servidor (`RUST_LOG=info`); los detalles internos de error solo se registran localmente y al cliente se le muestra un mensaje genérico.

---

## 10. Referencias

- `README.md`: visión general, roles, modelo académico y limitaciones.
- `docs/ARQUITECTURA.md`: modelo de datos, criptografía, protocolo de custodia AMXQ2, cabeceras, endurecimiento y API.
- `docs/MANUAL_USUARIO.md`: guía de uso diario por rol con capturas.
- `docs/sep/README.md`: documentación oficial SEP descargada con fuentes y SHA-256.
