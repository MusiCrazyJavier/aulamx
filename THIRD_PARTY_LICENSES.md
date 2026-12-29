# Licencias de terceros

AulaMX se distribuye como código bajo **GPL-3.0-or-later**, pero incorpora o
usa componentes de terceros que conservan sus propias licencias. Esta lista es
un resumen; los textos completos están en los archivos de cada componente y en
los manifiestos de dependencias (`Cargo.lock` y `package-lock.json`).

## Modelos embebidos (`models/`)

| Componente | Archivo | Licencia | Texto |
|---|---|---|---|
| YuNet (detección facial) | `models/face_detection_yunet_2026may.onnx` | MIT | `models/LICENSE-YuNet.txt` |
| SFace (reconocimiento facial) | `models/face_recognition_sface_2021dec.onnx` | Apache-2.0 | `models/LICENSE-SFace.txt` |

Ambas licencias son compatibles con GPL-3.0-or-later. AulaMX no carga
imágenes ni modelos desde internet en tiempo de ejecución.

## Bibliotecas Rust, JavaScript y del sistema

Las dependencias de Rust (definidas en `Cargo.lock`) y de la interfaz React
(definidas en `package-lock.json`) se usan bajo sus licencias respectivas
(MIT, Apache-2.0, BSD, ISC, MPL-2.0 u otras compatibles). No se modificaron
esas bibliotecas. Al compilar o redistribuir AulaMX deben conservarse sus
avisos de licencia; para un inventario exhaustivo por versión puede generarse
un SBOM con herramientas como `cargo-about`, `cargo-deny` o
`license-checker` a partir de los archivos de bloqueo incluidos.

AulaMX también se enlaza con SQLCipher (edición comunitaria), OpenSSL,
SQLite, ONNX Runtime, WebKitGTK/GStreamer (en el sistema operativo) y Tauri,
cada uno bajo su licencia respectiva.

## Documentación normativa de terceros

Los archivos de `docs/sep/` son documentos públicos de la Secretaría de
Educación Pública, del Diario Oficial de la Federación y del INAI, descargados
como referencia normativa y de diseño académico. **No están cubiertos por la
licencia GPL de AulaMX**; pertenecen a sus respectivas instituciones y se
incluyen sin fines de lucro. Consulte `docs/sep/README.md` para fuentes y
huellas de origen.

## Datos y marcas

- “AulaMX” es el nombre del proyecto; la licencia GPL no otorga permisos para
  usar el nombre, logotipos o signos distintivos del proyecto de forma que
  sugiera respaldo oficial no autorizado.
- Los datos de alumnos, capturas de ejemplo y credenciales de demostración no
  contienen información personal real; las instalaciones reales son
  responsabilidad de la institución que opera AulaMX.
