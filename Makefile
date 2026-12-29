.PHONY: ui deps test check build release server desktop custodian bundle bundle-deb clean

# Instala dependencias de la interfaz
deps:
	npm install

# Compila la interfaz React a dist/
ui:
	npm run build

# Pruebas del núcleo y de seguridad de la API
test:
	cargo test -p aulamx-core
	cargo test -p aulamx-server --test security

# Verificación de compilación de todo el workspace (incluye Tauri y custodia)
check:
	cargo check --workspace

# Compilación de depuración
build: ui
	cargo build -p aulamx-server -p aulamx-custodian -p aulamx

# Compilación optimizada de servidor, custodia y app de escritorio
release: ui
	cargo build --release -p aulamx-server -p aulamx-custodian -p aulamx

# Ejecuta el servidor local (abrir http://127.0.0.1:47821)
server:
	cargo run -p aulamx-server

# Ejecuta la app de escritorio Tauri
desktop: ui
	cargo run -p aulamx

# Instaladores de escritorio (todos los formatos nativos)
bundle: ui
	cargo build --release -p aulamx-server
	cargo tauri build

# Paquete .deb para Debian/Ubuntu (Linux) con servicio systemd de autoarranque
bundle-deb: ui
	cargo build --release -p aulamx-server
	cargo tauri build --bundles deb

# Construye la app custodia en release
custodian:
	cargo build --release -p aulamx-custodian

clean:
	cargo clean
	rm -rf dist
