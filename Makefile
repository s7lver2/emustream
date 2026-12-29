# Build y verificación de emustream.
# Uso: make help | make menu | make service | make panel | make test | make phase0-syntax

CARGO ?= cargo
NODE ?= node
BASH ?= bash

.PHONY: help menu service panel test phase0-syntax clean

help:
	@echo "make menu          - compila el menú Rust (release)"
	@echo "make service       - compila emustreamctl (release)"
	@echo "make panel         - compila el panel Tauri (release)"
	@echo "make test          - pruebas de menu/service/panel y sintaxis JS/bash"
	@echo "make phase0-syntax - bash -n de los scripts de fase 0"
	@echo "make clean         - target dirs"

menu:
	cd menu && $(CARGO) build --release

service:
	cd service && $(CARGO) build --release

panel:
	cd panel/src-tauri && $(CARGO) build --release

test:
	cd menu && $(CARGO) test
	cd service && $(CARGO) test
	cd panel/src-tauri && $(CARGO) test
	@if [ -f panel/ui/app.js ]; then $(NODE) --check panel/ui/app.js; fi
	@$(BASH) -n phase0/*.sh
	@$(BASH) tests/acceptance.sh --quick

phase0-syntax:
	@$(BASH) -n phase0/*.sh

clean:
	cd menu && $(CARGO) clean
	cd service && $(CARGO) clean
	cd panel/src-tauri && $(CARGO) clean