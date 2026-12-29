#!/usr/bin/env bash
# Genera el paquete .deb de AulaMX con el servidor incluido y la unidad systemd.
set -euo pipefail
cd "$(dirname "$0")/.."
make bundle-deb
