#!/usr/bin/env python3
"""Prepara los modelos ONNX de AulaMX.

- SFace (OpenCV Zoo, Apache-2.0): el archivo original enumera los pesos como
  entradas del grafo además de inicializadores. ONNX Runtime moderno emite
  advertencias y no los trata como constantes. Este script elimina esas
  entradas; los pesos se conservan intactos como inicializadores.
- YuNet 2026may (MIT) se usa tal cual.

Requiere: pip install onnx
"""
from pathlib import Path
import sys

try:
    import onnx
except ImportError:
    sys.exit("Falta el paquete 'onnx'. Instálalo con: python3 -m pip install onnx")

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "models"
src = MODELS / "face_recognition_sface_2021dec.original.onnx"
dst = MODELS / "face_recognition_sface_2021dec.onnx"

if not src.exists() and not dst.exists():
    sys.exit("No se encontró el modelo SFace. Ejecuta primero scripts/download_models.sh")

if src.exists():
    model = onnx.load(str(src))
    initializers = {i.name for i in model.graph.initializer}
    kept = [i for i in model.graph.input if i.name not in initializers]
    del model.graph.input[:]
    model.graph.input.extend(kept)
    onnx.checker.check_model(model)
    onnx.save(model, str(dst))
    print(f"SFace limpio guardado en {dst} (entradas: {[i.name for i in kept]})")
else:
    print(f"Ya existe {dst}; no se modificó.")
