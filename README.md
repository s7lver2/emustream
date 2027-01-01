# emustream

Consola retro para una tele con una Raspberry Pi 3B+ y un portátil para juegos pesados.
Menú propio en español, mando inalámbrico, guardados automáticos y administración desde un
panel Tauri en Windows. La v1 son las fases 0-2 (retro + administración); el streaming
(Wolf/Steam/Eden) es fase 3-5 y queda documentado, no implementado.

![estado](docs/VERIFICATION.md)

## Qué hay

- **`phase0/`**: pruebas de hardware en Raspberry Pi OS Lite: potencia/temperatura, mando con
  `evtest`, Moonlight contra Sunshine, emuladores RetroArch/PCSX-ReARMed y Wake-on-LAN, con
  runner y tabla de aceptación del spec.
- **`menu/`**: menú Rust con ventana real (winit/softbuffer en escritorio; backend SDL2/KMSDRM
  opcional con `--features sdl2` para Pi OS Lite, ver `docs/SDL2_BACKEND.md`), pestañas,
  emparejado, botones genéricos, pausa, guardados vía `emustreamctl`, avisos y apagado.
- **`service/`**: `emustreamctl` (CLI JSON y daemon opcional): biblioteca, guardados con 3
  copias, avisos con cola/sanitización, WoL, energía, actualizaciones con staging/rollback y
  emparejamiento.
- **`panel/`**: app Tauri 2 en Windows; frontend vanilla que replica el mockup y backend Rust
  que SSHea a la Pi con `emustreamctl`. La vista de control en directo es fase 5.
- **`proto/`**: contrato/JSON de ejemplo. La instalación y actualización se documentan en
  `docs/RUNBOOK.md` y `docs/guia-pi/`; la actualización con staging/rollback vive en
  `service/` (`emustreamctl update`). `scripts/` queda reservado para utilidades futuras.
- **`docs/`**: spec, arquitectura, protocolo, mockup, verificación, fase 0, runbook y decisiones.
- **`docs/guia-pi/`**: guía web estática y sin dependencias para preparar la Raspberry Pi de cero
  a menú; abrir `docs/guia-pi/index.html` en el navegador (ver `docs/guia-pi/README.md`).

## Clonar

Repositorio público: <https://github.com/s7lver2/emustream> (rama `master`). En Windows:

```powershell
git clone https://github.com/s7lver2/emustream.git E:\emustream
```

En la Raspberry Pi se clona igual y se ejecuta desde el propio clon (`~/emustream/phase0`,
`~/emustream/menu`); las actualizaciones son `git pull --ff-only`. La guía paso a paso de la
Pi está en `docs/guia-pi/index.html`.

## Quick start (sin hardware)

```bash
# Sintaxis y smoke sin compilar
make phase0-syntax
bash tests/acceptance.sh --quick

# Builds/tests de los tres componentes (requiere Rust/Node; ver VERIFICATION.md)
make test

# Fase 0: plan sin ejecutar nada
cd phase0 && bash runner/checklist --dry-run

# Una etapa concreta, con resultados frescos
bash runner/checklist --stage power,controller --dry-run
```

`tests/acceptance.sh` cubre sintaxis bash/JS, builds/tests, smoke de `emustreamctl
--root <tmp> status/games --json` y el runner de fase 0 en modo seco. Usa `--out` temporal
para no mezclar ejecuciones. Un `--dry-run` no es aprobación: la Pi debe ejecutar las etapas
reales con el operador y, si aplica, `--with-emulators --rom/--bios`.

## Builds y tests

- `make menu`, `make service`, `make panel`: builds release.
- `make test`: `cargo test` de menu/service/panel, `node --check` del frontend y `bash -n`
  de los scripts, más acceptance.
- `tests/acceptance.sh --quick`: `cargo check` en vez de test completo, para CI rápido.
- `menu`: `--selftest` valida 52/52 comprobaciones (navegación, wake, cola JSON, apagado
  anidado, sanitización y export); `--export-frames menu/out` genera 13 PNG de 1280x720.
  La ventana real se abre con `cargo run --release` (`--fullscreen` y `--frames N` para humo);
  en Pi OS Lite se compila con `--features sdl2` y `SDL_VIDEODRIVER=kmsdrm`
  (`docs/SDL2_BACKEND.md`). `cargo test` incluye tests de entrada, sesión y framebuffer sin
  ventana.

Requisitos: Rust (stable), Node para el frontend, `bash` y las herramientas de fase 0
(`awk`, `sed`, `grep`, `date`). El panel Tauri necesita las dependencias de Tauri/NSIS en su
plataforma. No hay hardware (Pi, portátil, Sunshine, mando) en este equipo, así que las
pruebas de fases 0/3-5 no se ejecutan.

## Estructura

```
emustream/
├── spec(1).md              especificación y plan por fases
├── emustream_mockup...html mockup de la consola
├── Makefile                build/test rápido
├── phase0/                 scripts de prueba + runner/checklist
├── menu/                   menú Rust
├── service/                emustreamctl (CLI/daemon)
├── panel/                  Tauri 2 (frontend + src-tauri)
├── proto/                  JSON/contrato de ejemplo
├── scripts/                vacío por ahora (reservado); ver docs/RUNBOOK.md
├── tests/acceptance.sh     verificación sin hardware
└── docs/                   arquitectura, protocolo, mockup, verificación,
                           fase 0, runbook, decisiones
```

## Estado y limitaciones

- **Fase 0**: scripts y runner implementados; `--dry-run` pasa sintaxis/plan en este equipo.
  La ejecución real en la Pi con 15 min de emuladores, Moonlight y WoL 5/5 está pendiente.
- **Fases 1-2**: menú, servicio y panel implementados y con pruebas (`make test` en 0).
  El panel usa un backend mock persistente cuando no hay SSH/hardware; la integración real
  con la Pi y el portátil queda pendiente. Ver `docs/VERIFICATION.md`.
- **Fases 3-5**: streaming, control en directo, instalación remota y extras: documentados y
  fuera de alcance de esta entrega.
- No hay secretos, ROMs ni BIOS en el repo; los datos de ejemplo son ficticios. No redistribuir
  juegos/BIOS sin licencia.
- El portátil es de uso diario de s7: preparar streaming sin tocar su sesión ni archivos; con
  tapa cerrada vigilar temperatura.