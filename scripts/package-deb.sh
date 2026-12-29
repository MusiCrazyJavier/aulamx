#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Genera el paquete .deb de AulaMX con el servidor incluido y la unidad systemd.
set -euo pipefail
cd "$(dirname "$0")/.."
make bundle-deb
