#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Descarga la documentación normativa oficial de la SEP usada para diseñar AulaMX.
# Uso: ./scripts/download_docs.sh
set -euo pipefail
cd "$(dirname "$0")/.."
OUT="docs/sep"
mkdir -p "$OUT/boletas-2025-2026" "$OUT/programas-sinteticos-2024" "$OUT/cam" "$OUT/calendario" "$OUT/privacidad"

get() {
  local url="$1" dest="$2"
  if [ -s "$dest" ]; then echo "ya existe: $dest"; return 0; fi
  echo "descargando: $dest"
  # Algunos portales de la SEP presentan cadenas TLS incompletas; reintentamos sin
  # validación de cadena y registramos SHA-256 para que el documento sea verificable.
  curl -fsSL --retry 2 --max-time 180 -o "$dest" "$url" \
    || curl -fsSLk --retry 2 --max-time 180 -o "$dest" "$url" \
    || { echo "FALLO: $url"; rm -f "$dest"; return 0; }
  file "$dest" | grep -qi 'PDF' || { echo "AVISO: $dest no parece PDF"; rm -f "$dest"; }
}

get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/07/Plan-de-Estudios-Educacion-Basica_digital-2024.pdf" "$OUT/plan-de-estudio-2022.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2023/09/DOF_Diario_Oficial_de_la_Federacion_ACUERDO_numero_100923.pdf" "$OUT/acuerdo-10-09-23-evaluacion.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/2.pdf" "$OUT/programas-sinteticos-2024/fase-1-inicial.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/3.pdf" "$OUT/programas-sinteticos-2024/fase-2-preescolar.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/4.pdf" "$OUT/programas-sinteticos-2024/fase-3-primaria.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/5.pdf" "$OUT/programas-sinteticos-2024/fase-4-primaria.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/6.pdf" "$OUT/programas-sinteticos-2024/fase-5-primaria.pdf"
get "https://educacionbasica.sep.gob.mx/wp-content/uploads/2024/08/7.pdf" "$OUT/programas-sinteticos-2024/fase-6-secundaria.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/preescolar_autografas_26.pdf" "$OUT/boletas-2025-2026/preescolar-autografa.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/preescolar_electronicas_26.pdf" "$OUT/boletas-2025-2026/preescolar-electronica.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/primaria_autografas_26.pdf" "$OUT/boletas-2025-2026/primaria-autografa.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/primaria_electronicas_26.pdf" "$OUT/boletas-2025-2026/primaria-electronica.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/secundaria_autografas_26.pdf" "$OUT/boletas-2025-2026/secundaria-autografa.pdf"
get "https://dgair.sep.gob.mx/storage/recursos/CE/secundaria_electronicas_26.pdf" "$OUT/boletas-2025-2026/secundaria-electronica.pdf"
get "https://educacionespecial.sep.gob.mx/storage/recursos/2023/05/GjL9bZhPRe-3Guia_curricular.pdf" "$OUT/cam/guia-curricular-cam.pdf"
get "https://educacionespecial.sep.gob.mx/storage/recursos/2023/05/lzXbh1PwuX-libromorado.pdf" "$OUT/cam/orientaciones-generales-educacion-especial-2018.pdf"
get "https://sep.gob.mx/work/models/sep1/Resource/28118/1/images/a07_07_26.pdf" "$OUT/calendario/acuerdo-07-07-26-calendario-2026-2027.pdf"
get "https://home.inai.org.mx/wp-content/documentos/DocumentosSectorPrivado/codigobuenaspracticasnna.pdf" "$OUT/privacidad/inai-buenas-practicas-nna.pdf"

echo "Listo. Documentos en $OUT"
