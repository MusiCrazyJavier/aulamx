#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Descarga los modelos de reconocimiento facial usados por AulaMX (OpenCV Zoo)
# y prepara la versión ONNX de SFace que usa la app.
# Uso: ./scripts/download_models.sh
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p models

get() {
  local url="$1" dest="$2"
  if [ -s "$dest" ]; then echo "ya existe: $dest"; return 0; fi
  echo "descargando: $dest"
  curl -fsSL --retry 3 --max-time 300 -o "$dest" "$url"
}

get "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/face_detection_yunet_2026may.onnx" "models/face_detection_yunet_2026may.onnx"
get "https://github.com/opencv/opencv_zoo/raw/main/models/face_recognition_sface/face_recognition_sface_2021dec.onnx" "models/face_recognition_sface_2021dec.original.onnx"
get "https://raw.githubusercontent.com/opencv/opencv_zoo/main/models/face_detection_yunet/LICENSE" "models/LICENSE-YuNet.txt"
get "https://raw.githubusercontent.com/opencv/opencv_zoo/main/models/face_recognition_sface/LICENSE" "models/LICENSE-SFace.txt"

if [ ! -s "models/face_recognition_sface_2021dec.onnx" ]; then
  # La conversión original lista los pesos como entradas del grafo además de
  # inicializadores; ONNX Runtime 1.20+ los ignora si no se retiran. El script
  # requiere el paquete Python `onnx` (pip install onnx).
  if python3 -c "import onnx" >/dev/null 2>&1; then
    python3 scripts/prepare_models.py
  else
    echo "ERROR: falta el paquete Python 'onnx'. Instálalo con: python3 -m pip install --user onnx"
    echo "Después ejecuta: python3 scripts/prepare_models.py"
    exit 1
  fi
fi

echo "Modelos listos en models/"
sha256sum models/*.onnx
