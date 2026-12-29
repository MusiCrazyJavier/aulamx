# Donación de AulaMX al Repositorio Nacional de Tecnología Pública (ATDT)

**Estado:** borrador listo para envío manual. **Aún no enviado** al portal.

El **Repositorio Nacional de Tecnología Pública** de la Agencia de Transformación
Digital y Telecomunicaciones (ATDT) permite consultar soluciones, **donar código**
y solicitar integración. El acceso se realiza con **Llave MX** en:

https://repositorionacional.atdt.gob.mx/

> Nota de preparación: el portal bloqueó el acceso automatizado (HTTP 403 por CDN)
> desde el entorno donde se preparó este documento, por lo que los nombres exactos
> de los campos del formulario deben confirmarse al abrirlo con Llave MX. Los datos
> de esta ficha están listos para copiar y pegar.

## 1. Datos de la solución

| Campo | Valor propuesto |
|---|---|
| Nombre | AulaMX |
| Versión | 0.1.2 |
| Tipo de solución | App y Web (escritorio Tauri + servidor local + interfaz web en red local) |
| Categoría sugerida | Administración / servicio educativo público (confirmar catálogo del portal) |
| Autor y donante | JavierFR (@MusiCrazyJavier), desarrollador independiente |
| Licencia | GPL-3.0-or-later (código); documentación de terceros en `docs/sep` no está bajo GPL |
| Repositorio | https://github.com/MusiCrazyJavier/aulamx |
| Release | https://github.com/MusiCrazyJavier/aulamx/releases/tag/v0.1.2 |
| Paquete Linux | `AulaMX_0.1.2_amd64.deb` (release v0.1.2) |
| SHA-256 `.deb` | `d3fcd07e30e3f1f295ff935e53ead80e57cb33e7493c52466dffd1d277a65ef9` |
| Documentación | `README.md`, `docs/MANUAL_USUARIO.md`, `docs/MANUAL_TECNICO.md`, `docs/ARQUITECTURA.md` |
| Idioma | Español (México) |
| Costo | Gratuito; sin cobro por licencia ni suscripción |

## 2. Descripción corta para el formulario

> AulaMX es un sistema de control escolar offline y de red local para escuelas de
> educación básica en México. Administra grupos, alumnos, asistencia, calificaciones,
> PCA (CAM), reportes y respaldos cifrados sin internet ni servidor central. Incluye
> roles diferenciados, gobernanza escolar con dos testigos, coberturas temporales
> de grupo y un servicio Linux con autoarranque que mantiene la base cifrada hasta
> un inicio de sesión autorizado.

## 3. Descripción ampliada

**Problema:** muchas escuelas de educación básica operan con registros dispersos,
equipos sin conexión estable y sin presupuesto para licencias propietarias o
servidores centrales; además necesitan proteger datos personales de menores.

**Solución:** AulaMX funciona en un equipo anfitrión Linux y en la red local de la
escuela. El servidor Rust sirve la interfaz React y una API REST local/LAN con
HTTPS propio. La base SQLCipher se mantiene cifrada; cada usuario desbloquea con su
contraseña (Argon2id + XChaCha20-Poly1305). El paquete `.deb` instala un servicio
systemd que arranca con el equipo y deja la base bloqueada hasta que un docente,
subdirector(a) o director(a) inicie sesión (también desde la red local).

**Capacidades principales:**

- Grupos, inscripción y expediente de alumnos; baja lógica con historial.
- Asistencia manual y reconocimiento facial local opcional (YuNet + SFace, sin nube;
  solo plantillas, no fotografías; con consentimiento).
- Calificaciones numéricas o cualitativas por campos/disciplinas, PCA para CAM,
  analítica y reportes PDF/Excel.
- Respaldos cifrados `.aulamx`, custodia en dispositivo separado con llave maestra
  de 24 horas y exportación abierta controlada.
- Roles director(a), subdirector(a), docente, secretaría (inactiva por defecto, con
  vigencia) y 1–3 autoridades escolares con consola aislada.
- Actos de autoridad y dirección con dos testigos que firman desde su propia sesión,
  recuperación con códigos personales, rescate local controlado y constancia.
- Coberturas temporales de grupo (suplencias) sin mezclar grupos, con conversión a
  asignación permanente.
- Funcionamiento completo sin internet ni servidor central; no hay telemetría ni
  envío de datos a la nube.

**Público objetivo:** escuelas de preescolar, primaria, secundaria y CAM; supervisiones
escolares, direcciones y equipos de apoyo académico; administraciones educativas
locales que requieran una solución reutilizable y auditable.

**Beneficios públicos:** elimina dependencia de licencias y servidores externos,
facilita la continuidad operativa ante cortes de internet, protege datos de menores
con cifrado y minimización, y permite auditoría local de acciones sensibles.

## 4. Requisitos e instalación

- **Probado en:** Linux x86_64 (Debian/Ubuntu y derivadas) con WebKitGTK 4.1,
  GStreamer y systemd. El código de plataforma está aislado; no hay instaladores
  probados para Windows/macOS en esta versión.
- **Equipo recomendado:** 4 GB RAM (mínimo 2 GB), 1 GB libre en disco, CPU x86_64.
  Cámara opcional. No requiere internet.
- **Instalación (paquete `.deb`):**

  ```bash
  sudo apt install ./AulaMX_0.1.2_amd64.deb
  systemctl status aulamx.service --no-pager
  ```

  El servicio guarda datos en `/var/lib/aulamx` (usuario `aulamx`, permisos `0700`).
  La configuración inicial y la restauración con base bloqueada se realizan en el
  anfitrión. Los clientes de la escuela usan `https://<IP-del-anfitrión>:47822`.

- **Compilación desde fuente:** Rust estable, Node.js ≥ 20 y dependencias de Tauri;
  ver `README.md` y `docs/MANUAL_TECNICO.md`. El paquete se genera con
  `make bundle-deb`.

## 5. Seguridad y privacidad

- Cifrado en reposo SQLCipher; DEK envuelta por contraseña con Argon2id y
  XChaCha20-Poly1305; custodia X25519 en dispositivo separado; llave maestra de 24 h
  ligada a la sesión.
- La base arranca bloqueada; el login de docente, subdirección o dirección la
  desbloquea (local o LAN) y el evento queda auditado (`base_desbloqueada`).
  Secretaría y autoridad no pueden desbloquearla.
- Cookies `HttpOnly`/`SameSite=Strict`, CSRF, validación de `Host`/`Origin`, TLS local
  con CA propia, bloqueo por intentos fallidos y auto-bloqueo por inactividad.
- Minimización de datos: plantillas faciales en lugar de fotografías, consentimiento
  para biometría, datos en texto claro solo en exportación abierta autorizada y
  auditada.
- **Aviso importante:** AulaMX es una herramienta independiente y no oficial; no
  cuenta con aval de la SEP ni de otra autoridad y no usa escudos ni símbolos
  oficiales. La escuela que lo adopte debe elaborar su aviso de privacidad y cumplir
  la normativa aplicable de protección de datos y seguridad de la información.

## 6. Licencia, autoría y marco de referencia

- **Licencia:** GPL-3.0-or-later. Archivos: `LICENSE`, `NOTICE`, `AUTHORS`,
  `THIRD_PARTY_LICENSES.md`, `CITATION.cff`, `SECURITY.md`.
- **Modelos de terceros:** YuNet (MIT) y SFace (Apache-2.0), compatibles con GPLv3.
- **Documentos normativos:** `docs/sep/` contiene documentos públicos de SEP, DOF e
  INAI descargados de internet como referencia de diseño pedagógico; pertenecen a
  sus instituciones y no están cubiertos por GPL.
- **Marco de referencia consultado (verificar vigencia al presentar):**
  - Acuerdo por el que se emiten las políticas y disposiciones para impulsar el uso
    y aprovechamiento de la informática, el gobierno digital, las TIC y la seguridad
    de la información en la Administración Pública Federal (DOF 06/09/2021),
    artículos 59–63 y 65: repositorio de software de la APF, titularidad de
    desarrollos financiados con recursos públicos y respeto a las condiciones
    originales en desarrollos basados en software libre.
  - Ley Federal del Derecho de Autor: protección del software como obra literaria
    (arts. 101–103), derechos morales y registro declarativo (arts. 162 y 168).
  - Ley Federal de Austeridad Republicana, art. 16, fracción III: priorización de
    licencias libres.
  - Lineamientos vigentes de la ATDT aplicables a desarrollo y licenciamiento de
    software público.

## 7. Capturas sugeridas para adjuntar en el portal

- `docs/img/dashboard.png` — tablero del director.
- `docs/img/manual/u03-grupos.png` — gestión de grupos.
- `docs/img/manual/u04-alumnos.png` — alumnos e inscripción.
- `docs/img/manual/u05-asistencia.png` — pase de lista.
- `docs/img/manual/u06-calificaciones.png` — captura de calificaciones.
- `docs/img/manual/u07-reportes.png` — reportes.
- `docs/img/manual/c01b-cobertura-creada.png` — coberturas temporales.
- `docs/img/manual/t09-red-local.png` — acceso en red local y certificado.

## 8. Si el portal responde “Su cuenta de usuario no está autorizado para ingresar”

Ese mensaje **no es un fallo de contraseña de Llave MX**: es una restricción de
autorización del propio Repositorio Nacional. La Ley Nacional para Eliminar
Trámites Burocráticos (DOF 16/07/2025) define el Repositorio Nacional de
Tecnología Pública como el instrumento donde los **Sujetos Obligados**
(dependencias y entidades federales, estatales, municipales y alcaldías, así
como los poderes y órganos autónomos) comparten el código de sus soluciones
(arts. 87, 91–93). Las donaciones se reciben a través de la Autoridad Nacional
(ATDT) mediante el mecanismo jurídico correspondiente; una persona física
independiente no es un Sujeto Obligado y normalmente no tiene rol de donante
habilitado en el portal.

Pasos cuando aparece ese mensaje:

1. Confirma que puedes iniciar sesión en https://www.llave.gob.mx (cuenta
   Llave MX nacional, no Llave CDMX ni una llave estatal) y que tu correo y
   teléfono están verificados. No crees otra cuenta Llave MX.
2. Guarda una captura del error con fecha y la URL del portal.
3. Llama al **Centro de Atención 079** (079 desde México, 24 h; desde el
   extranjero +52 55 2230 2101) o escribe a
   **llavemx@transformaciondigital.gob.mx** pidiendo que canalicen tu caso al
   área administradora del **Repositorio Nacional de Tecnología Pública /
   Centro Nacional de Tecnología Pública (CNTP)** de la ATDT. Pregunta
   expresamente si existe autorización para personas físicas donantes o cuál
   es el mecanismo para que una institución reciba la donación.
4. También puedes acudir a la ATDT (Calle El Oro 17, Col. Roma Norte, Alcaldía
   Cuauhtémoc, C.P. 06700, Ciudad de México) o a https://www.gob.mx/atdt.
5. Ruta institucional recomendada: pide a la **SEP** (o a una autoridad
   educativa estatal/municipal, que sí es Sujeto Obligado) que evalúe AulaMX y,
   si lo adopta, lo comparta/integre al Repositorio Nacional conforme a los
   arts. 91–93. La SEP puede solicitar la integración o firmar el instrumento
   jurídico correspondiente sin que tú cedas la titularidad de tu código; el
   código ya está publicado bajo GPL-3.0-or-later.
6. No firmes cesiones exclusivas ni condiciones incompatibles con GPL sin
   revisión legal. Mientras tanto, GitHub sigue siendo la fuente oficial y
   pública de AulaMX.

### Mensaje para 079 / llavemx@transformaciondigital.gob.mx

> Asunto: Solicitud de orientación para donar software al Repositorio Nacional de Tecnología Pública
>
> Buen día: al intentar ingresar a https://repositorionacional.atdt.gob.mx con mi cuenta Llave MX aparece el mensaje “Su cuenta de usuario no está autorizado para ingresar a este sistema. Por favor, contacte al administrador”. Soy desarrollador independiente y deseo donar gratuitamente el sistema AulaMX v0.1.2, publicado bajo licencia GPL-3.0-or-later en https://github.com/MusiCrazyJavier/aulamx y https://github.com/MusiCrazyJavier/aulamx/releases/tag/v0.1.2. AulaMX es una herramienta escolar independiente y no oficial, sin escudos ni símbolos oficiales. Agradezco su orientación para: (1) saber si una persona física puede ser autorizada como donante, o (2) identificar el área o Sujeto Obligado (por ejemplo SEP) que debe recibir la solicitud de integración. Quedo atento. JavierFR (@MusiCrazyJavier).

## 8. Qué falta y solo puede hacer el titular

El envío al portal requiere **Llave MX** y la aceptación personal de términos y
aviso de privacidad; no es posible hacerlo desde este entorno ni a nombre de otra
persona. Pasos:

1. Abrir https://repositorionacional.atdt.gob.mx/ e iniciar sesión con **Llave MX**.
2. Entrar a **Donar código** (o la opción equivalente del portal).
3. Revisar requisitos, términos, aviso de privacidad y si aceptan donaciones de
   personas físicas registradas; si el portal exige una institución, pedir a SEP o
   ATDT que registre/enlace AulaMX usando este expediente.
4. Copiar los campos de las secciones 1 a 5 de este documento. Si piden RFC,
   domicilio, entidad o teléfono, proporcione solo lo estrictamente requerido; no
   publique datos personales en el repositorio.
5. Pegar las URL del repositorio y del release `v0.1.2`; adjuntar capturas y, si lo
   permiten, el enlace a `AulaMX_0.1.2_amd64.deb` y `SHA256SUMS-0.1.2.txt`.
6. Confirmar que donar/publicar en el portal **no implique cesión exclusiva** ni
   condiciones incompatibles con GPL-3.0-or-later. Si aparece una cláusula así, no
   aceptar sin revisión legal; el código ya está disponible públicamente bajo GPL.
7. Guardar el folio/acuse y una captura de pantalla del envío. Compartir el enlace
   con SEP/ATDT si se solicitó apoyo institucional.
8. Cuando el portal publique la solución, agregar su enlace al `README.md` en una
   sección “Repositorio Nacional de Tecnología Pública”.

## 9. Mensaje breve listo para enviar a SEP o ATDT

> Asunto: Donación de AulaMX (software libre GPL-3.0-or-later) para el Repositorio
> Nacional de Tecnología Pública
>
> Respetables: pongo a disposición de la Secretaría y de la ATDT el sistema AulaMX
> v0.1.2, herramienta escolar independiente y no oficial para escuelas de educación
> básica en México, sin costo de licencia y sin dependencia de internet ni de un
> servidor central. Su código fuente está publicado en
> https://github.com/MusiCrazyJavier/aulamx bajo GPL-3.0-or-later, con paquete
> instalable para Linux en
> https://github.com/MusiCrazyJavier/aulamx/releases/tag/v0.1.2. El diseño tomó como
> referencia documentos normativos públicos de la SEP, el DOF y el INAI; no utiliza
> escudos ni símbolos oficiales. Solicito orientación para registrar la solución en
> el Repositorio Nacional de Tecnología Pública y, si corresponde, acompañar su
> evaluación técnica con la Secretaría. Quedo atento a los requisitos y al proceso
> de donación. Atentamente: JavierFR (@MusiCrazyJavier).
