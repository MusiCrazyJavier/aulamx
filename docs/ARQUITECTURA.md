# Arquitectura de AulaMX

Este documento describe las decisiones técnicas, el modelo de datos, los flujos de seguridad y las interfaces entre componentes. La visión de usuario está en el [`README.md`](../README.md).

## 1. Componentes

| Componente | Ruta | Responsabilidad |
|---|---|---|
| `aulamx-core` | `crates/aulamx-core` | Dominio, catálogo curricular, cripto, custodia, SQLCipher, auth, alumnos, asistencia, calificaciones, analítica, reportes, autoridades/actos, respaldo y visión. No depende de HTTP ni de Tauri. |
| `aulamx-server` | `crates/aulamx-server` | API REST con Axum, estáticos del SPA, TLS local, sesiones HTTP, consola aislada de autoridad, tareas de respaldo automático. |
| `aulamx-custodian` | `crates/aulamx-custodian` | App de custodia offline: identidad X25519, archivo cifrado con contraseña maestra, importación de instalaciones y respuesta a retos. |
| `aulamx` | `src-tauri` | Envoltura Tauri 2: si detecta un servicio AulaMX ya activo en `127.0.0.1:47821` se conecta a él; si no, arranca el servidor embebido. Abre la ventana en `http://127.0.0.1:47821`, habilita la cámara en WebKitGTK y guarda descargas en `Downloads/AulaMX`. |
| `aulamx-server` + `aulamx.service` | `crates/aulamx-server`, `src-tauri/packaging` | Servidor independiente empaquetado en el `.deb` como servicio systemd. Arranca en cada encendido como usuario de sistema `aulamx`, con datos en `/var/lib/aulamx`; mantiene la base bloqueada hasta un login académico. |
| Interfaz | `src` | SPA React 18 + TypeScript + Vite. Recharts para gráficas, lucide-react para iconos. Sin recursos remotos. |

El servidor es el único componente que abre la base. La interfaz no usa IPC de Tauri: consume la misma API que un navegador en la red local, lo que simplifica el empaquetado y las pruebas.

## 2. Arranque y estados

0. En Linux, el paquete `.deb` instala `aulamx.service` (systemd, `WantedBy=multi-user.target`, `User=aulamx`, datos en `/var/lib/aulamx`). El servicio arranca en cada encendido sin sesión gráfica y se reinicia si falla; `postinst` crea el usuario, migra datos legados si son únicos y habilita/inicia la unidad. La app de escritorio comprueba `/api/health` en `127.0.0.1:47821` y reutiliza el servicio; si no existe, arranca su propio `spawn_server`.
1. `spawn_server` crea/endurece directorios privados (`0700` para datos, `backups`, `tmp`, `archives`, `tls`), limpia archivos temporales de ejecuciones anteriores, lee `vault.json` (si existe) y prepara TLS local. Los archivos sensibles se escriben de forma atómica con permisos `0600`.
2. Se abre el listener HTTP en `127.0.0.1:47821` y, si hay IPv4 local, HTTPS en esa IPv4 en el puerto `47822` (no en `0.0.0.0`).
3. La tarea de respaldo automático revisa cada 10 minutos; a los 25 s del arranque hace el primer chequeo.
4. Estados de la sesión del servidor:
   - **Necesita configuración**: no hay `vault.json`. Solo el transporte local puede llamar `POST /api/setup`; si la instalación falla se limpian los archivos parciales para permitir reintentar.
   - **Bloqueado**: hay vault pero `db = None`. Un login de docente, subdirector(a) o director desenvuelve la DEK con el wrap de su contraseña, abre la base y ejecuta la autenticación normal. El mismo login sirve desde el transporte local y desde HTTPS LAN; el desbloqueo se audita como `base_desbloqueada` con el origen. Secretaría y las cuentas de autoridad no pueden desbloquear (las autoridades no tienen wrap de DEK). Mientras está bloqueada, el resto de la API responde `423 Locked`. Si el intento falla por cualquier motivo, la base vuelve a quedar bloqueada.
   - **Abierto**: base abierta con `OpenDb { conn, dek }` en memoria.
5. Al reiniciar, el servicio (o la app) vuelve a arrancar con la base bloqueada; las sesiones, concesiones y retos viven en memoria y se pierden.

## 3. Modelo de datos (SQLite/SQLCipher)

**Versión de esquema actual: `SCHEMA_VERSION = 5`.** Al abrir una base anterior, `init_schema` crea las tablas nuevas; si el `CHECK` de `users.rol` aún es el antiguo, `migrate_users_roles` reconstruye `users` (con `PRAGMA foreign_keys = OFF` fuera de la transacción) sin perder datos ni referencias. Es idempotente y se prueba con `PRAGMA foreign_key_check`.

Tablas principales:

- `users`: cuentas, rol (`director`, `subdirector`, `docente`, `secretaria`, `autoridad`), hash Argon2id, `must_change_password`, vigencia solo para secretaría, `activo`. Debe existir un solo director activo y como máximo un subdirector activo; las cuentas de autoridad no se borran físicamente y conservan al menos una activa.
- `settings`: configuración del plantel en JSON (`school`) y otros valores.
- `periods`: tres periodos con nombre y fechas.
- `classrooms`: nombre, nivel, grado, fase, `eval_mode`, docente, capacidad, ciclo, talleres (JSON), activo. Al cerrar un ciclo las aulas del ciclo anterior quedan `activo=0`; `list_classrooms` solo muestra las aulas del ciclo vigente, pero `get_classroom` y el historial siguen funcionando por id.
- `curriculum_items`: rubros evaluables del aula (campos, disciplinas o talleres), con campo, tipo, orden y `acreditable`.
- `students`: datos personales, tutor, notas, condición/diagnóstico, consentimiento biométrico, activo, creador. Los alumnos que egresan y se archivan se eliminan de esta tabla al cerrar el ciclo.
- `enrollments`: inscripción de alumno a aula y ciclo; `activo=0` + fecha/motivo para baja lógica. Índice único parcial: un alumno solo tiene una inscripción activa por ciclo. Al reinscribir se agrega una inscripción activa en el ciclo nuevo sin borrar las anteriores.
- `student_pca`: PCA por alumno y ciclo (diagnóstico, apoyos, ajustes, metas).
- `attendance_sessions` y `attendance_records`: sesión única por aula/fecha, estados `pendiente/presente/ausente/retardo/justificado`, método `manual/facial`, observación y auditoría.
- `grades`: única por alumno/rubro/periodo; `calificacion` entera o `nivel` cualitativo y `observacion`.
- `face_templates`: vectores de 128 `f32` (512 bytes little-endian), modelo usado, creador y fecha. Sin imágenes. La exportación abierta en texto claro omite esta tabla.
- `archives`: registro de archivos escolares externos (`.aulamxarch`): `archive_uid` único, ciclo, etiqueta, nombre de archivo, fecha, autor, conteos, tamaño, SHA-256, nonce y llave envuelta. No contiene expedientes.
- `cycle_closures`: bitácora estructurada de cada cierre (ciclo origen/destino, fecha, autor, conteos de promovidos/repetidores/archivados, aulas nuevas, archivo y respaldo).
- `audit_log`: eventos con fecha UTC, usuario, rol, acción, entidad y detalle.
- `authority_profiles(user_id, cargo, created_at)`: cargo de cada cuenta de autoridad.
- `authority_activations(user_id PK, code_hash, created_at, created_by)`: código de activación pendiente de un solo uso, sin columna de caducidad; solo se guarda su SHA-256 y se elimina al activarse. La exportación abierta la vacía.
- `authority_acts`: acta inmutable del acto de autoridad con tipo, fechas, autor, objetivo, `detalle_json`, `result_json`, motivo/referencia/resguardo opcionales, dos testigos (usuario, rol, fecha de firma) y `evidence_sha256`. Sin endpoints de modificación/borrado.
- `authority_act_documents(act_id PK, mime, blob, sha256)`: evidencia fotográfica/documental opcional, normalizada a JPEG en servidor; permanece cifrada en la base y se excluye de la exportación abierta.
- `authority_recovery_codes(id, user_id, code_hash, created_at, used_at)`: lote de 5 códigos de recuperación personales por autoridad, de un solo uso, guardados como SHA-256; se generan al activar, al recuperar (lote nuevo) o al regenerarlos la propia autoridad; la exportación abierta los elimina.
- `authority_sign_requests`: solicitudes de acto con firma asíncrona (`kind` director/authority/rescue, `action`, estado, `local_origin`, actor, objetivo, `payload_json`, `common_json`, evidencia opcional en blob JPEG, `evidence_sha256`, creada/expira 24 h, resultado y error). La evidencia se limpia al salir de pendiente/firmada.
- `authority_sign_signatures`: firmas/rechazos por solicitud y testigo (único por solicitud+usuario), con usuario, rol, decisión, motivo y fecha; nunca contiene contraseñas.
- `classroom_coverages`: coberturas temporales de grupo (suplencias): `classroom_id`, `official_teacher_id` histórico, `substitute_user_id`, `start_date`, `end_date` (nulo = hasta nuevo aviso), `motivo`, autor/fecha de creación, cierre (`ended_at`, `ended_by`, `ended_by_username`, `end_reason`) y `converted_permanent`. No modifica `classrooms.teacher_id` salvo al convertir a permanente; las coberturas abiertas impiden solapamientos para el mismo grupo.
- `settings.school` incluye `face_margin` (margen mínimo entre la 1.ª y 2.ª coincidencia facial, por defecto 0.08) y `auto_lock_minutes` (bloqueo por inactividad, 15 por defecto; 0 desactiva; rango 5–240).

`vault.json` (fuera de la base, permisos `0600`) contiene:

```json
{
  "version": 1,
  "vault_id": "16 hex",
  "created_at": "RFC3339",
  "wraps": [{ "user_id": 1, "username": "director", "salt_b64": "…", "nonce_b64": "…", "ciphertext_b64": "…" }],
  "custodian": { "key_id": "…", "public_key_b64": "…", "recovery_blob_b64": "…", "enrolled_at": "…" }
}
```

Los `wraps` se actualizan al cambiar/restablecer contraseñas y al crear usuarios. Las cuentas de autoridad **no tienen wrap** (no pueden desbloquear la base ni recuperar la DEK) y `verify_vault_matches_db` las excluye al validar un respaldo. `vault.json` se escribe en un archivo temporal aleatorio `0600` con `sync_all`, se renombra atómicamente y se sincroniza el directorio; se rechazan enlaces simbólicos y tamaños excesivos al leerlo. Las operaciones que cambian contraseña y vault confirman la transacción de base y revierten el vault si el commit falla. Si se pierde `vault.json`, la base no se puede abrir con contraseñas; un respaldo `.aulamx` incluye su propio vault y puede restaurarse con la custodia.

La conexión SQLCipher activa fija `cipher_memory_security=ON`, `foreign_keys=ON`, `temp_store=MEMORY`, `trusted_schema=OFF`, `secure_delete=ON` y WAL. El directorio de datos y los temporales son privados (`0700`); el archivo de base, vault, respaldos, archivos escolares y exportaciones temporales quedan en `0600` cuando el sistema de archivos lo permite.

## 4. Criptografía

| Uso | Algoritmo / construcción |
|---|---|
| Hash de contraseña de usuario | Argon2id v19, 19 MiB, t=2, p=1, sal 128 bits, salida 256 bits (formato PHC). |
| Derivación de clave desde contraseña para envolver DEK | Argon2id con los mismos parámetros y sal aleatoria de 128 bits. |
| Envoltura de DEK por usuario | XChaCha20-Poly1305; AAD = `aulamx-keywrap-v1|vault_id|user_id|username`. |
| Cifrado de base | SQLCipher con clave cruda de 256 bits. `cipher_memory_security=ON`. |
| Sellado de DEK para custodia | X25519 efímero + HKDF-SHA256 (salt = `vault_id`, info = `aulamx-custodian-seal-v1`) + XChaCha20-Poly1305. |
| Respuesta de llave maestra | ECDH X25519 (secreto efímero del reto × clave pública de custodia) → HKDF-SHA256 con nonce del reto; clave de respuesta por día UTC; AEAD con AAD que ata versión, bóveda, día, nonce y clave efímera. |
| Clave de respaldo | Aleatoria de 256 bits; se envuelve con `HKDF(DEK, salt=vault_id, info=aulamx-backup-wrap-v1)`. El AAD es SHA-256 de la serialización canónica del encabezado (sin los campos de la envoltura). |
| Clave de archivo escolar | Aleatoria de 256 bits (SQLCipher); se envuelve con `HKDF(DEK, salt=archive_uid, info=aulamx-archive-key-v1)` + XChaCha20-Poly1305 con AAD `aulamx-archive-v1|archive_uid`. |
| Tokens de sesión | 32 bytes aleatorios; el servidor guarda SHA-256. Cookie `HttpOnly`, `SameSite=Strict`, `Secure` en LAN. |

La DEK se limpia de memoria con `zeroize` al destruirse (`Dek` envuelve `Zeroizing<[u8;32]>`).

## 5. Protocolo de custodia y llave maestra

```text
Custodia (otro dispositivo)                         AulaMX (anfitrión)
─────────────────────────────                       ─────────────────────────────
init: genera (s, S = s·G); archivo cifrado
      muestra AMXE1.<key_id>.<S_base32>  ─────────▶  setup / custodia: guarda S
                                                     genera recovery_blob = Seal(S, DEK)
      import AMXI1.… (vault_id, blob)  ◀───────────  muestra AMXI1.<b64url(json)>
      acepta si S coincide; guarda DEK

                                                     reto = AMXQ2.<D|P>.<vault>.<b32(payload)>
                                                     HMAC-SHA256(K_auth, "AMXQ2|modo|vault|payload")
      respond: verifica HMAC + vigencia;       ◀────  K_auth = HKDF(DEK, vault, challenge-auth-v2)  [D]
        Z = s·E; RK = HKDF(Z|nonce, vault)              u Argon2id(clave_recuperación, salt(vault))   [P]
        bucket = día UTC; ct = AEAD(RK, DEK, AAD)
      respuesta = AMXR2.<bucket>.<b64url(ct)> ─────▶  Z = e·S; misma RK; descifra DEK
                                                     verifica que DEK coincide con la base
                                                     autorización de 24 h ligada a la sesión
```

- El reto se guarda en memoria, es de un solo uso y expira a los 10 minutos. Una respuesta inválida en restauración puede reintentarse mientras el reto siga vigente; en la validación de llave maestra el reto se consume y liga a la sesión que lo creó. La concesión resultante se guarda por hash de sesión y se revoca al cerrar sesión, cambiar contraseña, bloquear la base o invalidar las sesiones del usuario; `cleanup` descarta concesiones y retos cuya sesión ya no existe.
- **Autenticación del reto (`AMXQ2`)**: el cuerpo del reto lleva 56 bytes de datos (nonce, clave efímera y fecha) seguidos de 32 bytes de HMAC-SHA256. En modo `D` la clave HMAC es `HKDF(DEK, vault_id, "aulamx-challenge-auth-v2")`; el servidor la deriva al generar el reto y la custodia al verificarlo con la DEK importada. En modo `P` (recuperación, sin DEK previa) la clave es `Argon2id(clave_autorización, salt = SHA-256("aulamx-recovery-challenge-v2|" || vault_id)[..16])`; AulaMX recibe la clave en `POST /api/recovery/challenge` y la custodia la pide al operador. La clave no se almacena en la base ni en el respaldo; debe tener 10–256 caracteres. La custodia rechaza el reto si el HMAC no coincide o si la fecha está fuera de la ventana de tolerancia (±15 min / 5 min de adelanto máximo).
- Se acepta el día UTC actual o el anterior (desfase de reloj) en la respuesta. La autorización dura 24 h desde la validación.
- La autorización se exige para `POST /api/export/database` y queda ligada a la **sesión concreta** de director que respondió el reto; no se comparte con otra sesión del mismo usuario ni sobrevive al logout, al bloqueo por inactividad o al cambio de contraseña.
- En restauración, el reto y la respuesta usan el vault del **respaldo** (no el de la instalación actual) y la DEK recuperada es la del respaldo; se valida descifrando la base y el vault del respaldo antes de aplicar.
- Si la instalación no tiene custodia y la base está abierta en la misma bóveda, se permite restaurar con la DEK actual mediante el código especial `ACTUAL` y sesión de director. No se permite con la base bloqueada.
- La app custodia guarda su archivo con `0600`, escritura atómica y directorio dedicado `0700`; exige contraseña maestra de 10 a 256 caracteres (también cuando se usa `AULAMX_CUSTODIAN_PASSPHRASE`), limpia con `zeroize` los buffers de secreto y rechaza enlaces simbólicos.
- La clave de autorización de recuperación puede configurarse por `AULAMX_CUSTODIAN_RECOVERY_PIN` solo para automatización/pruebas; en uso real se pide sin eco en la custodia y en la pantalla de restauración.

## 6. Formato de respaldo `.aulamx`

```text
"AULAMXBAK1" (10 bytes)
u32 LE: longitud del encabezado JSON
encabezado JSON:
  format, app_version, created_at, label, school, vault_id, vault, db_size, db_sha256,
  wrap_nonce_b64, wrapped_backup_key_b64
base SQLCipher cifrada con la clave de respaldo (db_size bytes)
```

- La base se exporta con `sqlcipher_export` a un archivo nuevo con clave aleatoria de respaldo; el temporal y el sobre se escriben con permisos privados y de forma atómica.
- La clave de respaldo se sella con la DEK actual; el AAD cubre el hash del encabezado para detectar alteraciones.
- Restaurar: verificar sobre y SHA-256, desenvolver clave de respaldo con la DEK fuente, abrir la base y comprobar `integrity_check`, esquema, vault contra usuarios y límites de tamaño; crear una copia nueva cifrada con la DEK fuente y verificarla abriéndola en solo lectura con la DEK destino; instalar de forma atómica (respaldo previo, cerrar conexión, apartar los archivos anteriores, renombrar y escribir vault) y revertir archivos/vault si algo falla. Tras aplicar se revocan todas las sesiones, concesiones y retos.
- Las cargas de restauración se limitan a 512 MB, se guardan en `tmp` privado y se conservan como máximo 3 pendientes (2 h); las pendientes antiguas y los temporales se eliminan. `list_backups` omite enlaces simbólicos y archivos mayores a 512 MB.
- Antes de reemplazar la base se crea un respaldo `previo_restauracion` si la base estaba abierta.
- La exportación abierta usa `sqlcipher_export` con clave vacía; se verifica que el resultado empiece con `SQLite format 3\0`, se eliminan de la copia las plantillas biométricas (`face_templates`), la evidencia de actos (`authority_act_documents`), los códigos de activación (`authority_activations`), los códigos de recuperación (`authority_recovery_codes`), las solicitudes y firmas pendientes (`authority_sign_requests`, `authority_sign_signatures`), se limpia `authority_acts.evidence_sha256` y se ejecuta `VACUUM` con `secure_delete`; el archivo temporal se crea en `tmp` privado `0600` y se elimina siempre al terminar o fallar (además de la limpieza al arrancar).
- El cierre de ciclo crea un respaldo `previo_cierre` antes de modificar la base y replica los `.aulamxarch` nuevos a `<respaldo>/archives/`. Los respaldos `.aulamx` siguen conteniendo solo la base activa; para trasladar una instalación completa hay que llevar también la subcarpeta `archives`.

### Archivo escolar `.aulamxarch`

- Es una base SQLite/SQLCipher **independiente** con clave aleatoria de 256 bits, `journal_mode=DELETE`, `synchronous=FULL` y `secure_delete=ON`. Su estructura: `meta` (formato `aulamx-archive-v1`, centro, CCT, ciclo, periodos, fecha/autor de cierre), `students` (expediente y PCA en JSON), `grades` (instantánea de calificaciones, niveles y observaciones con metadatos del rubro) y `attendance`.
- La base activa solo conserva el registro en `archives` con la llave envuelta por la DEK. El visor valida que el nombre registrado sea un componente simple terminado en `.aulamxarch` (sin rutas ni `..`), comprueba tamaño y SHA-256 contra el registro antes de descifrar y abre el archivo en `archives/` o `<carpeta_respaldos>/archives/` (rechazando enlaces simbólicos) con `SQLITE_OPEN_READ_ONLY` + `PRAGMA query_only=ON`; desenvuelve la llave, valida el formato, responde la consulta y cierra la conexión. No adjunta el archivo a la base activa ni lo mantiene abierto.
- Antes de eliminar egresados de la base activa, `write_archive` reabre el `.aulamxarch` recién escrito en solo lectura, ejecuta `quick_check`, verifica formato y conteos de alumnos/aulas y confirma que el archivo no empieza con el encabezado SQLite en claro. El archivo se crea con permisos `0600` y se replica con escritura atómica.
- La búsqueda escapa `%`, `_` y `\\` con `LIKE ... ESCAPE` y limita la consulta a 100 caracteres.
- Si la DEK no corresponde, la huella/tamaño no coincide o el archivo físico falta, el visor devuelve un error explícito (`MasterInvalid`, `BadRequest`, `NotFound` o formato inválido).

## 7. Sesiones, CSRF y cabeceras

- Login (`POST /api/auth/login`): si la base está bloqueada, se desenvuelve la DEK con el wrap del usuario; luego se verifica el hash de contraseña. Solo `director`, `docente` y `subdirector` pueden desbloquear, tanto por transporte local como por HTTPS LAN; `secretaria` y `autoridad` no (la autoridad no tiene wrap, por lo que sin base abierta su login falla). Un desbloqueo exitoso registra `base_desbloqueada` con el origen (`equipo anfitrión` o `red local`). Si la cuenta no está activa/vigente se rechaza y la base vuelve a quedar bloqueada ante cualquier fallo. Se registran intentos fallidos: bloqueo de 5 minutos tras 5 fallos por cuenta, límite global de 120 intentos por minuto, usuarios inexistentes con verificación Argon2id señuelo y entradas de bloqueo solo para cuentas existentes. Usuarios con formato/longitud inválida se rechazan sin tocar la base.
- Cada petición autenticada lee el usuario actual de la base (no confía en el rol de la sesión), verifica actividad/vigencia y aplica `must_change_password`. Los cambios de rol/desactivación invalidan las sesiones del usuario; los grupos de un docente/director que deja de serlo activo quedan sin responsable. `require_user` rechaza con 403 a las cuentas de autoridad en todas las rutas del portal general; solo pueden usar `/api/auth/*` y `/api/authority/*`. El subdirector pasa las comprobaciones académicas (grupos/alumnos/asistencia/calificaciones/PCA/analítica/facial/reportes/archivo) pero todas las rutas administrativas siguen exigiendo `director`.
- La llave maestra se concede por hash de sesión; retos y concesiones se borran al cerrar sesión, al cambiar contraseña, al bloquear la base, al invalidar las sesiones del usuario o al restaurar. La sesión se invalida por completo (24 h absolutas, 8 h de inactividad) y la cookie se borra con los mismos atributos (`Secure` en LAN).
- **Bloqueo de la base**: `POST /api/auth/lock` (solo local; docente, subdirector o director) audita `base_bloqueada_manual`, cierra SQLCipher, limpia DEK/sesiones/concesiones/retos/intentos y responde borrando la cookie. El servidor revisa cada 15 s `run_auto_lock_if_idle`: si `auto_lock_minutes > 0` y pasaron esos minutos desde `last_activity` (última petición autenticada, login o setup), audita `base_bloqueada_inactividad` y bloquea; no bloquea mientras haya una restauración pendiente. `auto_lock_minutes` se configura en Ajustes (5–240; 0 desactiva; 15 por defecto).
- **Red local acotada**: el listener HTTPS LAN se liga a la IPv4 local anunciada por `if_addrs` (`lan_ip`), no a `0.0.0.0`; si no hay IPv4 local, la LAN queda deshabilitada y solo funciona `127.0.0.1`. El firewall del anfitrión debe restringir el puerto `47822` a la subred escolar (ver manual técnico).
- Middleware de Host: se rechaza con `421` cualquier `Host` que no sea `localhost`, `127.0.0.1`, `::1`, el nombre del equipo o una IP de sus interfaces locales (defensa contra DNS rebinding).
- Middleware CSRF/origen: para `/api` se rechaza `Sec-Fetch-Site: cross-site`; si existe `Origin` debe coincidir con `Host`; todo método distinto de GET/HEAD/OPTIONS exige `X-Requested-With: AulaMX`. No hay CORS abierto.
- Middleware de cabeceras: CSP restrictiva (sin scripts inline, `frame-src 'none'`, `frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, `Permissions-Policy` (solo cámara para el propio origen), `Cross-Origin-Opener-Policy` y `Cross-Origin-Resource-Policy: same-origin`, `X-Permitted-Cross-Domain-Policies: none`. Toda respuesta de `/api` lleva `Cache-Control: no-store` y `Pragma: no-cache`. Los errores internos se registran localmente y al cliente solo se devuelve un mensaje genérico.
- El servidor LAN usa HTTPS con certificado firmado por una CA local. El certificado del servidor se renueva en cada arranque para incluir las IP actuales; la CA se conserva. El fingerprint mostrado es SHA-256 del certificado del servidor. La carpeta `tls/` es `0700`; certificados y llaves se escriben de forma atómica con `0600` y se rechazan enlaces simbólicos.
- Límites de cuerpo: 24 MB generales en la API (suficiente para la imagen de cámara codificada de 12 MB), 16 KB para login/cambio de contraseña/activación de autoridad, 4 KB para logout, 64 KB para configuración inicial, 16 MB para los actos de autoridad con evidencia codificada y 512 MB solo para `recovery/upload`. Las imágenes de cámara se validan a 12 MB, 10 000 px por lado y 48 megapíxeles antes de decodificar (mitiga bombas de descompresión). Búsquedas de archivo limitadas a 100 caracteres; reportes a 1000 alumnos seleccionados; calificaciones a 10 000 filas; textos de entrada con topes de longitud y sin caracteres de control.

## 8. API REST (resumen)

Todas las rutas cuelgan de `/api`. Respuestas de error: `{ "error": "...", "code": "..." }`.

- Públicas: `GET /health`, `GET /setup/status`, `GET /catalog`, `GET /catalog/curriculum`, `GET /tls/ca.pem`, `POST /setup` (solo local y sin instalar).
- Auth: `POST /auth/login`, `POST /auth/logout`, `GET /auth/me`, `POST /auth/change-password`.
- Grupos: `GET/POST /classrooms`, `GET/PUT /classrooms/{id}`, `GET /classrooms/{id}/items`, `GET/POST /classrooms/{id}/coverages`, `POST /coverages/{id}/end`, `POST /coverages/{id}/permanent`.
- Alumnos: `GET/POST /classrooms/{id}/students`, `GET/PUT /students/{id}`, `POST /students/{id}/baja`, `GET/PUT /students/{id}/pca`, `GET /students/{id}/card`.
- Asistencia: `GET/POST /classrooms/{id}/attendance`, `GET /classrooms/{id}/attendance/history`.
- Calificaciones: `GET/PUT /classrooms/{id}/grades`.
- Analítica: `GET /dashboard`, `GET /classrooms/{id}/analytics`.
- Rostro: `GET /face/status`, `POST/DELETE /students/{id}/face`, `POST /classrooms/{id}/reconocer`.
- Reportes: `POST /reports/boletas`, `/reports/calificaciones.xlsx`, `/reports/asistencia.pdf`, `/reports/asistencia.xlsx`, `/reports/resumen.pdf`; `GET /reports/history`.
- Usuarios: `GET/POST /users` (la lista omite cuentas de autoridad), `PUT /users/{id}`, `POST /users/{id}/reset-password`, `GET /teachers` (lista mínima de docentes/dirección para subdirección), `GET /audit`.
- Autoridad escolar: `POST /authority/activate` (sin sesión, base abierta; devuelve códigos de recuperación), `POST /authority/recover` (sin sesión, base abierta; código de recuperación), `POST /authority/recovery-codes` (autoridad autenticada), `GET /authority/status`, `GET /authority/staff` (solo autoridad), `GET /authority/rescue/candidates` (director, local, 0–1 activadas), `POST /authority/sign-requests/director` (autoridad o director), `/authority` (autoridad), `/rescue` (director local, break-glass), `GET /authority/sign-requests/mine`, `GET /authority/sign-requests/pending` (testigos), `POST /authority/sign-requests/{id}/sign` (sesión+contraseña del testigo), `/execute` (solo actor), `/cancel` (solo actor), `GET /authority/sign-requests/{id}/evidence` (actor o testigo elegible), `GET /authority/acts`, `GET /authority/acts/{id}/evidence` (solo autoridad; audita la consulta). Los endpoints antiguos que recibían contraseñas de testigos en la petición del actor no se exponen.
- Configuración y custodia: `GET/PUT /config`, `GET/POST /custody`.
- Respaldos y llave: `GET/POST /backups`, `POST /export/database`, `GET /master/status`, `POST /master/challenge`, `POST /master/respond`.
- Cierre de ciclo y archivo escolar: `GET /cycle/close/preview`, `POST /cycle/close` (solo director); `GET /archives`, `GET /archives/{id}/students?q=...`, `GET /archives/{id}/students/{student_id}` (dirección, subdirección y docencia).
- Recuperación (solo local): `POST /recovery/upload`, `/recovery/challenge`, `/recovery/respond`, `/recovery/apply`.

## 9. Catálogo curricular

`catalog::curriculum_for(tipo_plantel, nivel, grado, eval_mode, talleres)` genera los rubros:

- **Cualitativa** (`preescolar`, `cam`): cuatro campos; en CAM se agregan talleres. Si el nivel es `formacion_trabajo`, los rubros son solo los talleres (o “Formación para la Vida y el Trabajo” si no se especifican).
- **Numérica por campos** (primaria): cuatro campos.
- **Numérica por asignaturas**: primaria (Español, Inglés, Artes, Matemáticas, Ciencias Naturales, Formación Cívica y Ética, Geografía, Historia, Educación Física, Educación Socioemocional/Tutoría) o secundaria según grado:
  - 1.º: Biología y Geografía; 2.º: Física (sin Geografía); 3.º: Química (sin Geografía).
  - Tecnología, Educación Física y Educación Socioemocional/Tutoría en el campo De lo Humano y lo Comunitario.
  - Educación Socioemocional/Tutoría se marca `acreditable = false`.
- Escalas: primaria 1.º 6–10; primaria 2.º–6.º y secundaria 5–10; cualitativa sin números. Los niveles cualitativos son `requiere_apoyo`, `en_proceso`, `logrado`, `destacado`.

Al crear un aula se insertan los rubros. Si se edita un aula sin alumnos ni calificaciones se pueden regenerar; con alumnos se bloquean nivel, grado, modo y talleres. Los grupos no se borran: se desactivan. En el cierre de ciclo las aulas promovidas heredan `eval_mode`, talleres, capacidad y docente del aula de origen, y reciben nuevos rubros calculados con `curriculum_for` para el nivel, grado y modo destino.

## 10. Analítica

- **Asistencia por alumno**: `presente + retardo + justificado` cuentan como asistido sobre el total de registros no pendientes.
- **Matriz del tablero**: por aula y campo, promedio de calificaciones o % de logro (logrado/destacado) en el periodo; tonos: bien (≥8 o ≥70 %), medio (≥6 o ≥40 %), riesgo, sin datos.
- **Alertas**: grupo sin docente, grupo sin alumnos, sin pase de lista en día hábil, pase abierto, captura incompleta, alumnos con asistencia bajo la meta, promedio bajo, rubros reprobados o “requiere apoyo”.
- **Tendencia**: tres periodos por campo; **asistencia semanal**: últimas cuatro semanas (lunes a domingo).
- **Áreas de oportunidad**: rubros con menor resultado normalizado; el tablero muestra hasta 8 y la interfaz 6.
- **Analítica de grupo**: promedio o % de logro por rubro, distribución (Excelente/Bueno/En desarrollo/Requiere apoyo o niveles cualitativos), alumnos en riesgo.
- **Perfil del alumno**: promedio general o % de logro acumulado, trayectoria por periodo, observaciones, asistencia, PCA y plantillas.
- En grupos cualitativos el tablero usa `unidad = "porcentaje"`; en numéricos, `"promedio"`. No se muestran rankings públicos.

## 11. Reportes

- **PDF** con `printpdf 0.7`: fuentes Helvetica/Helvetica Bold integradas, WinAnsi (acentos y ñ). El título de metadatos es ASCII; el título visible va dibujado. Se dibujan tablas, cajas, texto envuelto, encabezados y pies con número de página. Las boletas son horizontales (carta); el resumen de grupo también es horizontal; la asistencia es vertical.
- **XLSX** con `rust_xlsxwriter`: formatos, anchos, combinaciones de celdas, filtro automático, paneles congelados, hojas adicionales de observaciones y sesiones.
- **Boletas**: siempre muestran los tres periodos. El promedio final por rubro solo aparece cuando los tres periodos están capturados; la situación de acreditación sigue las reglas del Acuerdo 10/09/23. En CAM se añade la PCA.
- Todos los reportes se registran en `audit_log` con `accion = reporte_*`; el tablero cuenta los reportes académicos del periodo.

## 12. Reconocimiento facial

- **YuNet** (`face_detection_yunet_2026may.onnx`, entrada dinámica `[1,3,H,W]` con H y W múltiplos de 32): se redimensiona la imagen si supera 960 px de lado, se rellena con ceros, se alimenta en BGR 0–255. Se decodifican las salidas de los strides 8, 16 y 32 (`cls`, `obj`, `bbox`, `kps`), puntuación `sqrt(cls*obj)`, umbral 0.6, NMS IoU 0.3.
- **Alineación**: similitud (rotación + escala + traslación) por mínimos cuadrados sobre 5 puntos hacia los puntos de referencia de ArcFace/SFace en 112×112; muestreo bilineal.
- **SFace** (`face_recognition_sface_2021dec.onnx`, entrada `data` `[1,3,112,112]`): RGB 0–255 sin normalizar, salida `fc1` de 128 dimensiones, normalizada L2. Similitud coseno. Umbral configurable (0.42 por defecto).
- **Plantillas**: 512 bytes por vector, máximo 3 por alumno, almacenadas solo dentro de SQLCipher. Se requiere consentimiento.
- **Inscripción**: un solo rostro, puntuación de detección ≥ 0.7.
- **Reconocimiento**: se comparan todos los rostros detectados contra las plantillas de alumnos activos con consentimiento del aula; por cada rostro se agrupa la mejor similitud por alumno, se ordena y solo se propone la mejor si supera el umbral y además saca al segundo alumno un margen `face_margin` (por defecto 0.08, configurable 0–0.30). Si el margen no se cumple, la lectura se cuenta como `coincidencias_ambiguas` y no se propone. En la interfaz, con marcado automático se exigen dos lecturas consecutivas del mismo alumno; el docente siempre revisa y confirma. No incluye detección de vida (anti-spoofing): para mayor riesgo, usar pase manual o un modelo pasivo de liveness offline validado y con licencia compatible. La interfaz no guarda fotogramas.
- El motor ONNX se carga perezosamente la primera vez y se protege con un mutex.

## 13. Tauri y escritorio

- `src-tauri` comprueba primero si ya hay un AulaMX respondiendo en `127.0.0.1:47821` (servicio `aulamx.service` del `.deb`); si existe, abre la ventana contra ese servicio y no arranca otro proceso. Si no, arranca `aulamx-server` embebido (runtime Tokio de Tauri) y crea la ventana con `WebviewUrl::External("http://127.0.0.1:47821")`; si el puerto está ocupado, intenta 47831/47832.
- `on_download` redirige las descargas a `~/Descargas/AulaMX` (o el directorio de descargas del sistema) con nombres únicos, saneados (sin controles ni separadores, sin `.`/`..` ni nombres reservados de Windows). Los blob descargados por la interfaz (reportes, exportación) se guardan ahí.
- `on_navigation` limita la ventana al servidor local (`http://127.0.0.1` en el mismo puerto de la app); permite `blob:`, `data:` y `about:` para descargas/renderizado y bloquea cualquier destino externo. `tauri.conf.json` declara una CSP equivalente a la del servidor.
- `on_permission_request` permite cámara para la ventana de la app y deja el resto al comportamiento por defecto; no consulta la URL dentro del callback (evita bloquear el hilo de UI de WebKitGTK). La navegación restringida y la CSP impiden cargar páginas externas en esa ventana.
- En Linux, `enable_linux_media_capture` usa `webkit2gtk` para activar `enable-media-stream` (desactivado por defecto en WebKitGTK). En Windows/macOS no se requiere.
- Datos del servicio `.deb`: `/var/lib/aulamx` (usuario/grupo `aulamx`, `0700`). Datos de la app sin servicio (desarrollo): `app_data_dir` (Linux: `~/.local/share/mx.aulamx.app`) con permisos privados aplicados por el servidor (`0700`).
- No se usa `tauri-plugin-*` ni IPC; las capacidades se limitan a `core:default`.

## 14. Decisiones y compromisos

- **Rust primero**: toda la lógica sensible, cripto, base, visión y reportes están en Rust. La interfaz es web local por requisito visual; no hay servidores ni código de negocio en JavaScript.
- **Offline por diseño**: no hay dependencias de red en tiempo de ejecución. Los modelos y la interfaz se compilan dentro de los binarios (los estáticos se embeben en release; en debug se leen de `dist`).
- **Contraseñas iniciales aleatorias**: se prefiere no incluir credenciales fijas en el código. Las cuentas se crean en la instalación y las contraseñas se muestran una sola vez.
- **Baja lógica**: una baja o retiro normal nunca elimina el expediente del alumno; solo se eliminan sus plantillas biométricas. La única eliminación física es la de egresados en un cierre de ciclo, y ocurre únicamente después de escribir y registrar su expediente completo en un archivo cifrado externo verificable.
- **Secretaría inactiva por defecto**: el director decide cuándo y con qué vigencia se activa.
- **Custodia separada**: la llave que recupera la DEK no vive en el anfitrión. La respuesta de llave maestra está atada al reto, al día UTC y al dispositivo de custodia.
- **Simplicidad operativa**: SQLite/SQLCipher y un solo proceso servidor son suficientes para la escala objetivo (hasta ~500 alumnos y ~20 clientes). Si se requiere multiplantel o decenas de miles de registros concurrentes, se debería migrar a PostgreSQL con cifrado a nivel de columna y el mismo modelo de custodia.
- **Independencia del servidor central**: AulaMX opera completo en el plantel sin servidor central de secretaría; la base local es la fuente de verdad para autenticación, desbloqueo, dirección, actos de autoridad, respaldos, reportes y cierre de ciclo. Un servidor central futuro solo recibirá paquetes cifrados; no podrá ordenar cambios locales ni ser requisito de disponibilidad.
- **Autoridades sin llave de base**: las cuentas de autoridad se separan del personal académico, no tienen wrap de DEK ni acceso al portal; se protegen con contraseña convencional sin caducidad, código de activación de un solo uso sin caducidad (solo hash), consola aislada y actos firmados por dos testigos.

## 15. Cierre de ciclo, reinscripción y archivo escolar

- **Alcance**: solo el director. `close_preview` arma la vista previa por aula activa del ciclo vigente con el siguiente paso y destinos permitidos; `close_cycle` valida todas las decisiones (un destino por cada alumno activo, aula y destino válidos), el ciclo nuevo consecutivo (`AAAA-AAAA`, siguiente año), las fechas y los tres periodos. No permite cerrar si ya existen aulas en el ciclo nuevo.
- **Siguiente paso**: en escuelas regulares se promueve dentro del mismo nivel mientras el grado no sea terminal. En CAM se promueve de inicial a preescolar 1.º, de preescolar 3.º a primaria 1.º, de primaria 6.º a secundaria 1.º y de secundaria 3.º a formación para la vida y el trabajo (grado 0) cuando `cam_tipo` es `basico_fpt` o `laboral`. En CAM, si no hay siguiente paso, el destino por defecto es `repetir`; en regulares, un grado terminal sugiere `egresar`. El director puede cambiar cualquier destino entre los permitidos.
- **Orden de operaciones**: (1) respaldo `previo_cierre`; (2) si hay egresados, construir el `.aulamxarch` y obtener nombre, SHA-256 y llave envuelta; (3) transacción única: registrar el archivo, crear aulas destino con sus rubros, crear inscripciones activas del ciclo nuevo para quienes continúan, eliminar de `students` a los egresados (cascada a `grades`, `attendance_records`, `student_pca`, `face_templates` y `enrollments`), desactivar aulas del ciclo anterior, actualizar `school` y `periods`, insertar `cycle_closures` y auditoría; si la transacción falla se elimina el archivo físico recién creado; (4) `VACUUM` de la base activa y copia del archivo nuevo a `<respaldo>/archives/`.
- **Nombres de aulas**: al promover se ajusta el nombre del aula de origen (grado o nivel, conservando la letra si existe) y se desambigua con sufijo ` (2)`, ` (3)`… dentro del mismo cierre. Las inscripciones anteriores se conservan para el historial; la consulta de alumnos activos usa la inscripción más reciente del ciclo vigente.
- **Visor**: `archive_students` y `archive_student_detail` abren el archivo en solo lectura bajo demanda y lo cierran al terminar. `archive_student_detail` devuelve datos del alumno, centro, periodos, calificaciones por rubro/periodo, asistencias con resumen, PCA y observaciones. La API exige dirección, subdirección o docencia; secretaría y autoridad no acceden. Ver sección 6 para validaciones de ruta, huella y verificación previa al borrado.
- **Validaciones de cierre**: el ciclo nuevo debe ser exactamente el siguiente año consecutivo al actual; fechas y tres periodos se validan contra el calendario; los nombres de periodo no contienen controles y están acotados. Cualquier fallo de la transacción elimina el archivo recién creado y conserva el respaldo `previo_cierre`.

## 16. Auditoría de seguridad y endurecimiento

Hallazgos corregidos en la auditoría (con pruebas de regresión en `crates/aulamx-server/tests/security.rs` y `crates/aulamx-core/tests/cierre_ciclo.rs`):

- **Sesiones/llave maestra**: la concesión de llave maestra ya no era por usuario sino por sesión; cerrar sesión no la revocaba. Ahora se guarda por hash de sesión, se borra al logout/cambio de contraseña/restauración y los retos se ligan a la sesión que los creó.
- **Desbloqueo fallido**: un error distinto de credenciales inválidas durante un login con la base bloqueada podía dejar la base abierta. Ahora cualquier fallo restaura el estado bloqueado.
- **Fuerza bruta/DoS**: se añadieron validación y topes de usuario/contraseña, límite global de intentos, Argon2id señuelo para usuarios inexistentes, límites de cuerpo por ruta, topes de filas/selecciones/búsquedas y validación de dimensiones de imagen antes de decodificar.
- **Origen/Host/CSRF**: se añadió lista blanca de `Host`, verificación de `Origin` contra `Host`, rechazo de `Sec-Fetch-Site: cross-site` y cabeceras COOP/CORP/`no-store` en API; CSP y `frame-src 'none'`; los errores internos ya no exponen detalles al cliente.
- **Archivos**: permisos `0700`/`0600`, escritura atómica de vault/llaves/respaldos/archivos, rechazo de enlaces simbólicos, limpieza de temporales al arrancar, exportación temporal privada eliminada siempre, validación de nombres de archivo del archivo escolar, verificación de huella/tamaño antes de abrir y verificación `quick_check` antes de borrar egresados.
- **Restauración**: se verifica la copia re-cifrada con la DEK destino antes de instalarla, la instalación aparta los archivos anteriores y revierte base y vault si falla, se limitan restauraciones pendientes y tamaño de listado, y se revocan sesiones antes de instalar.
- **Consistencia de datos**: actualizaciones de contraseña/vault con reversión si falla el commit, `setup_installation` limpia archivos parciales para reintentar, `active_students_basic`/listados exigen alumno activo, se bloquean inscripciones/edición/PCA en grupos de ciclos cerrados y el historial de reportes de docentes solo muestra los propios.
- **Custodia/Tauri**: archivo de custodia privado y atómico, buffers secretos con `zeroize`, política de contraseña también para la variable de entorno, y en Tauri navegación restringida al servidor local, descargas saneadas y CSP explícita.
- **Segunda ronda**: retos `AMXQ2` autenticados con HMAC (modo D con DEK, modo P con clave de autorización de recuperación), respuestas `AMXR2` ligadas al modo y con ventana de vigencia verificada por la custodia; bloqueo manual y automático por inactividad con limpieza de estado en memoria; listener LAN ligado a la IP local; exportación abierta sin plantillas biométricas; margen top-2 y doble lectura para reconocimiento facial; pruebas `security.rs` ampliadas (6 en esa ronda; 8 en total con la Fase 1).

## 17. Fase 1.1: subdirección, autoridades, firmas por sesión y rescate

- **Esquema v4**: se añaden `authority_recovery_codes`, `authority_sign_requests` y `authority_sign_signatures` a las tablas de la Fase 1 (`authority_profiles`, `authority_activations`, `authority_acts`, `authority_act_documents`). Las bases anteriores migran al abrirse sin perder datos.
- **Alta y activación**: `POST /api/setup` exige 1–3 cuentas de autoridad (`username`, `nombre`, `cargo`) sin wrap de DEK. El código de activación `AMXA1.` (20 bytes Base32, 160 bits) se guarda solo como SHA-256 y no caduca por tiempo. Al activarlo con `POST /api/authority/activate`, la cuenta define contraseña (política 10–256, letra y número), queda `must_change_password=0` y recibe **cinco códigos de recuperación** `AMXRC1.` de 16 bytes aleatorios en Base32; se guardan solo como SHA-256 en `authority_recovery_codes`. Los endpoints de activación/recuperación requieren base abierta y no crean sesión.
- **Recuperación personal**: `POST /api/authority/recover` valida cuenta de autoridad activa + código de recuperación (comparación en tiempo constante), actualiza contraseña, invalida todas las sesiones de esa cuenta, elimina el lote anterior y devuelve cinco códigos nuevos. `POST /api/authority/recovery-codes` hace lo mismo para la autoridad autenticada tras verificar su contraseña actual.
- **Subdirección**: rol separado con facultades académicas equivalentes a dirección (grupos, alumnos, bajas lógicas, asistencia, calificaciones, PCA, analítica, rostro, reportes, archivo), desbloqueo/bloqueo local, firma como testigo y posibilidad de ser promovido a director(a). Sin acceso a usuarios, bitácora, respaldos, custodia, configuración, cierre, exportación ni consola de autoridad. Solo un subdirector(a) activo.
- **Dirección única y promoción**: `resolve_director_action` permite `promover` a docente **o subdirector(a)** activo, `crear` cuenta nueva o `restituir` director inhabilitado (solo autoridad); el director en funciones solo `promover`/`crear` (entrega voluntaria). Al ejecutar se inhabilita a los directores activos anteriores, se actualiza el vault con la contraseña temporal, se limpian grupos del promovido y se invalidan las sesiones del saliente y del nuevo titular.
- **Solicitudes y firmas por sesión (API sin contraseñas de testigos)**: el actor crea una solicitud (`kind` director/authority/rescue) con evidencia opcional normalizada; se guarda en `authority_sign_requests` con vencimiento de 24 h. `GET /api/authority/sign-requests/pending` lista las solicitudes para testigos elegibles (docente, secretaría, subdirección) que tengan sesión abierta; la SPA (`WitnessPopupHost`) sondea cada ~2.5 s y muestra un modal con datos y evidencia. `POST .../{id}/sign` exige la sesión del testigo y su contraseña actual en su propia petición; usa una transacción `BEGIN IMMEDIATE`, permite exactamente dos firmas afirmativas, registra usuario/rol/fecha y nunca guarda la contraseña. Un rechazo cierra la solicitud. Solo el actor puede ejecutar (`POST .../execute`) tras revalidar las dos firmas, los roles/actividad vigentes y el objetivo; el resultado con contraseña temporal o código se devuelve una sola vez al actor. También existen `GET .../mine`, `POST .../cancel`, `GET .../{id}/evidence` (solo actor/testigo).
- **Rescate local (break-glass)**: `GET /api/authority/rescue/candidates` y `POST /api/authority/sign-requests/rescue` solo están disponibles para el director autenticado en transporte local y cuando `count_activated_authorities <= 1`. Con cero activadas permite regenerar el código de una cuenta existente o crear una si hay cupo; con una activada solo permite regenerar el código de esa misma autoridad. Requiere dos testigos con firma por sesión y queda auditado (`rescate_autoridad`); con dos o más autoridades activadas devuelve `403`. Esto resuelve los bloqueos detectados en la simulación de periodo sin abrir la administración de autoridades al director en operación normal.
- **Datos/evidencia**: la evidencia de solicitudes se guarda en `authority_sign_requests.evidence_blob` (JPEG normalizado, SHA-256) y se copia a `authority_act_documents` al ejecutar; se limpia en rechazo/cancelación/expiración/ejecución. La exportación abierta elimina evidencia de actos y solicitudes, códigos de activación/recuperación y solicitudes/firmas.
- **Pruebas**: `tests/authority.rs`, `tests/authority_async.rs` (2 pruebas: firmas por sesión, rechazo/cancelación, evidencia, recuperación, exportación, rescate en ambos supuestos y promoción de subdirección), `tests/coverage.rs` (coberturas temporales), `tests/migration_bootstrap.rs` y 10 pruebas de seguridad del servidor, incluidas `consola_autoridad_aislada_y_desbloqueo_por_roles`, `desbloqueo_remoto_por_login_en_red_local`, `firmas_por_sesion_rescate_recuperacion_y_promocion_de_subdireccion_api` y `coberturas_temporales_api_y_conversion_permanente`. Total del núcleo: 26 pruebas; E2E real con múltiples ventanas de testigos, popup, evidencia, recuperación y coberturas temporales verificadas con Playwright/Chromium.

## 18. Visión futura: sincronización multiplantel cifrada (no implementada)

Esta fase no está implementada en el código; se documenta el contrato acordado para no comprometer la operación local:

- **Principio**: la app local sigue siendo la fuente de verdad y funciona 100 % sin el servidor central. El servidor central solo recibe, valida, deduplica y agrega paquetes; nunca autentica, desbloquea ni modifica la base local.
- **Paquetes**: por ciclo escolar y corte/periodo/cierre, versionados, firmados y cifrados en tránsito/reposo, con `school_uid` inmutable, tipo, secuencia, idempotencia y acuses; contenido mínimo solicitado por secretaría (sin contraseñas, DEK, vault, biometría, fotografías de alumnos, evidencia documental ni datos no requeridos).
- **Cola local**: `sync_outbox` persistente con reintentos y confirmación (ack) antes de borrar; si el servidor está días sin conexión, los paquetes se acumulan y se envían cuando vuelva. La interfaz mostrará última sincronización y estado desactualizado; “datos en vivo” significa casi en vivo cuando cada plantel tenga conexión.
- **Privacidad de menores**: minimización, contratos de datos, auditoría y exclusión explícita de biometría/fotos/datos no pedidos.
- **Fase 2 pendiente**: módulo de constancias/resumen de reportes entregados en papelería a secretaría (confirmación de recepción sin exponer calificaciones, constancia imprimible y resumen PDF/XLSX), también local e independiente del servidor central.

## 19. Coberturas temporales de grupo (suplencias)

- **Principio**: el grupo conserva su docente oficial en `classrooms.teacher_id`. Una cobertura temporal (`classroom_coverages`) otorga acceso académico temporal a otra cuenta sin reasignar el grupo ni copiar/mezclar alumnos. Sirve para docentes enfermos, personal de dirección (que ya tiene acceso global, pero la cobertura documenta la responsabilidad temporal) y maestros de otro plantel dados de alta como cuenta `docente` sin grupos oficiales.
- **Vigencia**: `start_date` y `end_date` opcionales (nulo = hasta nuevo aviso). La cobertura solo es efectiva cuando `ended_at IS NULL` y la fecha local está dentro del rango; las programadas a futuro no dan acceso todavía. No se permiten coberturas abiertas solapadas para el mismo grupo. El estado se calcula como `activa`, `programada`, `vencida`, `finalizada` o `convertida`.
- **Acceso efectivo**: `CLASSROOM_SELECT` une la cobertura activa de hoy y expone `coverage_id`, `coverage_substitute_id`, `coverage_substitute_name`, `coverage_start`, `coverage_end`. `can_view_classroom`/`can_manage_classroom` permiten a un `docente` si es `teacher_id` o sustituto con cobertura activa; `list_classrooms` incluye ambos tipos de grupo. El docente oficial conserva su acceso durante la cobertura. Las funciones que antes comparaban `teacher_id == actor.id` (alumno, edición, rostro) usan ahora los helpers de classrooms.
- **Datos y trazabilidad**: no se crean calificaciones/asistencias duplicadas: todo queda en las tablas del grupo/alumno/periodo. `attendance_sessions.creado_por`, `attendance_records.registrado_por`, `grades.actualizado_por`, `student_pca.updated_by` y `audit_log` registran al usuario real que capturó, que puede ser el sustituto.
- **Gestión**: solo dirección/subdirección (`require_academic_lead`) crean (`POST /api/classrooms/{id}/coverages`), finalizan (`POST /api/coverages/{id}/end`) o convierten en permanente (`POST /api/coverages/{id}/permanent`). El sustituto debe ser una cuenta activa/vigente de rol `docente`, `subdirector` o `director`, distinta del titular. `GET /api/classrooms/{id}/coverages` es visible para dirección/subdirección, el docente oficial y quien tenga cobertura en el grupo.
- **Finalizar y hacer permanente**: finalizar cierra la cobertura antes de tiempo; el sustituto pierde acceso. Hacer permanente solo se permite con una cobertura activa: actualiza `classrooms.teacher_id = substitute_user_id`, marca `converted_permanent=1`, cierra la cobertura y cualquier otra abierta del grupo y audita `cobertura_permanente` con docente anterior/nuevo. Cambiar el docente oficial por `update_classroom`, desactivar el grupo o cerrar el ciclo finaliza las coberturas abiertas correspondientes.
- **Interfaz**: `ClassroomsPage` muestra a dirección/subdirección un botón **Cobertura** por grupo con alta, historial, finalización y conversión permanente; a un docente sustituto le separa **Mis grupos oficiales** de **Coberturas temporales** y `classroomDisplayName` etiqueta el grupo en todos los selectores (Asistencia, Alumnos, Calificaciones, Reportes, perfil). Para un maestro de otro plantel se crea primero una cuenta `docente` en Usuarios y se cambia su contraseña temporal.
- **Pruebas**: `tests/coverage.rs` (26ª prueba del núcleo), `coberturas_temporales_api_y_conversion_permanente` (9ª prueba de API) y E2E Playwright con director, maestro externo y conversión permanente.
