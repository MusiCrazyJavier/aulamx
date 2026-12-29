# Política de seguridad

## Versiones soportadas

Las versiones publicadas en el repositorio oficial
(https://github.com/MusiCrazyJavier/aulamx) reciben correcciones de seguridad
en la rama `main`.

## Cómo reportar una vulnerabilidad

No abra un issue público con detalles explotables. Utilice el reporte privado
de vulnerabilidades de GitHub:

1. En el repositorio, entre a **Security → Advisories → Report a vulnerability**
   (o **Seguridad → Avisos → Informar una vulnerabilidad**).
2. Describa la versión afectada, el impacto, los pasos de reproducción y, si
   es posible, una propuesta de mitigación.
3. Evite incluir datos personales reales de alumnos, contraseñas, llaves o
   bases de datos de una instalación real.

Se confirmará la recepción y se coordinará la divulgación responsable. Para
asuntos que no sean vulnerabilidades (licenciamiento, atribución, uso
institucional), use los datos de contacto de `AUTHORS`.

## Alcance

AulaMX se diseñó para operar en una red escolar de confianza, sin internet y
con base de datos cifrada SQLCipher. Quedan fuera de alcance los ataques que
requieran control físico o de administrador del equipo anfitrión mientras la
base está desbloqueada, así como vulnerabilidades de dependencias externas no
corregidas en la versión soportada.
