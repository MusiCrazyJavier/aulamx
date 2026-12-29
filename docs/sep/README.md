# Documentación normativa de referencia

Documentos oficiales descargados el **25 de diciembre de 2026** desde portales de la SEP, el DOF y el INAI. Se guardan en este repositorio para que AulaMX pueda desarrollarse y auditarse sin depender de internet.

## Advertencias de descarga y vigencia

- Algunos portales de la SEP (`dgair.sep.gob.mx`, `educacionespecial.sep.gob.mx`) presentaron cadenas TLS incompletas; `scripts/download_docs.sh` reintenta con `curl -k` solo en esos casos. Los archivos se verificaron como PDF válidos y se registra su SHA-256 para detectar alteraciones.

- La evaluación se basa en el **Acuerdo 10/09/23**, vigente y avalado por la SCJN en 2026. Los formatos de boleta descargados son los del ciclo **2025–2026**, últimos publicados en la página de formatos de certificación de la DGAIR al momento de la descarga. AulaMX genera sus propios reportes inspirados en esa estructura; si la entidad o la SEP publican nuevos formatos, ajústense las plantillas de reportes.

- El calendario 2026–2027 es el federal (Acuerdo 07/07/26). Las escuelas pueden ajustar fechas en la configuración de AulaMX.

- Los documentos son obra de sus instituciones. Se incluyen sin fines de lucro como referencia normativa; consulte los términos de uso de cada portal.

## Catálogo de archivos

| Archivo | Documento | Fuente | SHA-256 | Uso en AulaMX |
|---|---|---|---|---|
| `plan-de-estudio-2022.pdf` | Plan de Estudio para la educación preescolar, primaria y secundaria 2022 (edición digital 2024). SEP, Subsecretaría de Educación Básica. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/07/Plan-de-Estudios-Educacion-Basica_digital-2024.pdf> | `2596067448331cc1d54dd0836321484970472c4c3236cca16e52db21d2fa440f` | Fases 1–6, campos formativos, ejes articuladores y evaluación formativa. |
| `acuerdo-10-09-23-evaluacion.pdf` | Acuerdo número 10/09/23: normas generales para la evaluación del aprendizaje, acreditación, promoción, regularización y certificación. DOF 27/09/2023. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2023/09/DOF_Diario_Oficial_de_la_Federacion_ACUERDO_numero_100923.pdf> | `8f98e5a06f074bce1b8821169f8d2cb35e93321dead31718781b680f0fa7f672` | Norma vigente (avalada por la SCJN en 2026). Tres periodos, escalas, acreditación y promoción. |
| `programas-sinteticos-2024/fase-1-inicial.pdf` | Programa Sintético de la Fase 1: Educación Inicial. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/2.pdf> | `d0eb73e9612e7bf7b19b3387ba71b6aab186e19866aeba791ba744b75bb07d7d` | Referencia para grupos de inicial en CAM. |
| `programas-sinteticos-2024/fase-2-preescolar.pdf` | Programa Sintético de la Fase 2: Educación Preescolar. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/3.pdf> | `f981c30ea9619f5841f4729a6f697951e035eff78c1e1042d02d0d5d663c8702` | Contenidos y PDA por campo formativo. |
| `programas-sinteticos-2024/fase-3-primaria.pdf` | Programa Sintético de la Fase 3: Primaria 1.º y 2.º. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/4.pdf> | `17c27441ba7863abbf0de9c2a29a9b48ccca2a379cad6058c81ad7c02e5c4edd` | Contenidos y PDA por campo formativo. |
| `programas-sinteticos-2024/fase-4-primaria.pdf` | Programa Sintético de la Fase 4: Primaria 3.º y 4.º. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/5.pdf> | `36e0c3cdbc3221cdf9c4b9f3ec9e889f98060249fc0ab1ddecd419b28bcbe734` | Contenidos y PDA por campo formativo. |
| `programas-sinteticos-2024/fase-5-primaria.pdf` | Programa Sintético de la Fase 5: Primaria 5.º y 6.º. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/6.pdf> | `eb1f3b146e45b34a715f310ede78f016b25d991ec32eb8e43ac69a7755f7fb90` | Contenidos y PDA por campo formativo. |
| `programas-sinteticos-2024/fase-6-secundaria.pdf` | Programa Sintético de la Fase 6: Educación Secundaria. | <https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/7.pdf> | `8e907bd1968369a34858f88c87aa0fbc500a7f60048a26e2d5af50df3fbc928d` | Contenidos y PDA por disciplina y campo formativo. |
| `boletas-2025-2026/preescolar-autografa.pdf` | Boleta de evaluación de preescolar, ciclo 2025–2026, firma autógrafa. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/preescolar_autografas_26.pdf> | `766e594b678fc3a3ed913c771e78bc8d1d702d80e455f63c18f7000dd9cff888` | Referencia de estructura para el informe cualitativo de AulaMX. |
| `boletas-2025-2026/preescolar-electronica.pdf` | Boleta de evaluación de preescolar, ciclo 2025–2026, firma electrónica. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/preescolar_electronicas_26.pdf> | `b181f77d14a67725381c8fcae43db3879011d4ad3d9b40ed07acde1fee69d964` | Incluye campos de sello digital y folio. |
| `boletas-2025-2026/primaria-autografa.pdf` | Boleta de evaluación de primaria, ciclo 2025–2026, firma autógrafa. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/primaria_autografas_26.pdf> | `3b028c5905872db263e446ec84fb3408660ad79be9a46e3a40a69932d689d200` | Campos formativos, tres periodos, promedio final, observaciones y asistencias. |
| `boletas-2025-2026/primaria-electronica.pdf` | Boleta de evaluación de primaria, ciclo 2025–2026, firma electrónica. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/primaria_electronicas_26.pdf> | `f1d48918263b8a80f9142d7d32819aea074e17173db1746fcef851119edd1bb8` | Incluye campos de sello digital y folio. |
| `boletas-2025-2026/secundaria-autografa.pdf` | Boleta de evaluación de secundaria, ciclo 2025–2026, firma autógrafa. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/secundaria_autografas_26.pdf> | `5fe0c474df56d6cd99d02b063e507fe7a67541000c25b05caaff825c8f757dcd` | Disciplinas agrupadas por campo formativo, tres periodos y promedio final. |
| `boletas-2025-2026/secundaria-electronica.pdf` | Boleta de evaluación de secundaria, ciclo 2025–2026, firma electrónica. DGAIR. | <https://dgair.sep.gob.mx/storage/recursos/CE/secundaria_electronicas_26.pdf> | `6dcab2d99afa95a97bc2d73ad537fa8012874682ece1147ad2c2b9b6a0bf585f` | Incluye campos de sello digital y folio. |
| `cam/guia-curricular-cam.pdf` | Guía curricular para Centros de Atención Múltiple. SEP, Educación Especial. | <https://educacionespecial.sep.gob.mx/storage/recursos/2023/05/GjL9bZhPRe-3Guia_curricular.pdf> | `fb7303595894b3c084a4380cbba83fe3a340f9ed6cb47cf02d718c8176861340` | PCA, evaluación psicopedagógica, apoyos y ajustes razonables. |
| `cam/orientaciones-generales-educacion-especial-2018.pdf` | Orientaciones generales para el funcionamiento de los servicios de educación especial (edición 2018). SEP. | <https://educacionespecial.sep.gob.mx/storage/recursos/2023/05/lzXbh1PwuX-libromorado.pdf> | `a310968eb673ee9849ab170d2dbcc55346f56d3ddeff4efad58201a004f7111e` | Organización y funcionamiento de CAM y USAER. |
| `calendario/acuerdo-07-07-26-calendario-2026-2027.pdf` | Acuerdo número 07/07/26: calendarios escolares del ciclo lectivo 2026–2027. DOF 15/07/2026. | <https://sep.gob.mx/work/models/sep1/Resource/28118/1/images/a07_07_26.pdf> | `2f59e45edf222541e8d4ae8e709092492b2ec07b2a1c78636ff755295ea039a5` | 185 días; inicio 31/08/2026 y fin 09/07/2027 para educación básica. |
| `privacidad/inai-buenas-practicas-nna.pdf` | Código de buenas prácticas para orientar el tratamiento en línea de datos personales de niñas, niños y adolescentes. INAI. | <https://home.inai.org.mx/wp-content/documentos/DocumentosSectorPrivado/codigobuenaspracticasnna.pdf> | `f579d473acaab42969258104f3402fcea96e99d20d662e6bd7034b4e470d8fa9` | Referencia de privacidad; no es normativa de la SEP. |

## Modelos de reconocimiento facial

- **YuNet (detección de rostros, entrada dinámica), OpenCV Zoo, licencia MIT.**  
  Archivo: `models/face_detection_yunet_2026may.onnx` · SHA-256: `ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0`  
  Fuente: <https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet> · Uso: Detección de hasta 50 rostros por fotograma; salida de cajas, puntuación y 5 puntos faciales.
- **SFace (reconocimiento, MobileFaceNet + pérdida SFace), OpenCV Zoo, licencia Apache 2.0.**  
  Archivo: `models/face_recognition_sface_2021dec.onnx` · SHA-256: `ae6a6ac44d2bdc87924e75fb23d8212430dd24f037f5e035c21deff99afc8b61`  
  Fuente: <https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface> · Uso: Embeddings normalizados de 128 dimensiones. La versión del repositorio se limpió con `scripts/prepare_models.py` para retirar pesos de la lista de entradas del grafo.

Las licencias completas están en `models/LICENSE-YuNet.txt` y `models/LICENSE-SFace.txt`.
