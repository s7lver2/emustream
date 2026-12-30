# Verificación de entrega

Este documento explica cómo se verifica emustream **sin hardware real** y qué queda pendiente
para la Raspberry Pi / el portátil. La ejecución de fases 0, 3 y 4 requiere el equipo físico;
no se declara aprobado nada que no se haya ejecutado.

El repo público está en <https://github.com/s7lver2/emustream> (rama `master`). La Pi lo clona
directamente en `~/emustream`; las actualizaciones se hacen con `git pull --ff-only`.

## Estado de la Raspberry Pi (30 dic 2026)

Primera conexión real con la Pi hecha, aún sin ejecutar las pruebas de hardware de fase 0:

- Raspberry Pi OS Lite (Debian 12 bookworm, `aarch64`), kernel `6.12.119+rpt-rpi-v8`,
  905 MB de RAM totales (~597 MB disponibles en reposo), 59 GB de microSD (51 GB libres).
- `vcgencmd` operativo vía `raspi-utils` 20251002-1~bookworm (`raspi-utils-dt` + `libdtovl0`);
  `libraspberrypi0` y `libraspberrypi-bin` ya no están instalados (el choque de `apt` del
  `libdtovl0 : Breaks: libraspberrypi0` queda resuelto usando `raspi-utils`).
- Reposo: `temp=38.6'C`, `throttled=0x0`. Grupos del usuario `emustream`: incluye `input`,
  `video` y `render`. `git` 2.39.5 instalado.
- Repo clonado en `~/emustream` y `phase0/runner/checklist --dry-run --out results/plan` ejecutado
  en la Pi: `PASS=10 FAIL=0 WARN=1 SKIP=2 DRYRUN=2`, `ESTADO: INCOMPLETO (hay SKIP o DRYRUN)`
  (el WARN es que aún no hay Moonlight; los SKIP, Moonlight y WoL sin `--host/--appid` ni
  `--wol-mac/--wol-ip`). De las etapas reales, `power` ya está aprobada; siguen pendientes
  el barrido de `controller`, `emulators`, `moonlight` y `wol`.
- Corregido un fallo del runner detectado al ejecutar la primera etapa real en la Pi:
  `run_child` hacía `bash "$@"` sin quitar el nombre de la etapa y lanzaba
  `bash: power: No such file or directory` (código 127) en `power`/`controller`. Ahora hace
  `shift` y llama al script hijo; se añadió prueba de regresión en `tests/acceptance.sh`
  (`runner/checklist ejecuta la etapa real (power)`, `--power-stress 0`). `check_power.sh`
  también menciona ya `raspi-utils` en vez de `libraspberrypi-bin`.
- Tras el arreglo, humo real de la etapa `power` en la Pi con 10 s de carga (`--power-stress 10
  --power-interval 2 --out /tmp/power-check`): `PASS=18 FAIL=0 WARN=2 SKIP=0 DRYRUN=0`,
  temperatura 36.5 °C en reposo → 41.3 °C máxima, `throttled=0x0`. Es solo un humo: el
  criterio de la fase 0 pide los 300 s de carga y la prueba de mando.
- Etapa `power` completa en la Pi (`--stage power,controller --yes --power-stress 300
  --out results/potencia-mando-2`): **PASS**. 36.5 °C en reposo → **53.2 °C máxima** tras
  300 s de carga con 4 hilos, `throttled=0x0` en todo el tramo y sin mensajes de
  under-voltage. El único WARN era el del modelo (`Raspberry Pi 3 Model B Plus Rev 1.3`
  no coincidía con `*3B+*`); corregido en `check_power.sh`.
- Detectado y corregido un segundo fallo en `check_controller.sh` al conectar un mando
  Xbox 360 por USB: leía `/sys/class/input/eventN/{ev,abs,keys}` (no existen; las
  capacidades están en `device/capabilities/{ev,abs,key}`), `has_bit` no entendía los
  bitmaps sysfs de varias palabras hex y `input_dev_name` buscaba `eventeventN`,
  devolviendo nombres vacíos. Ahora `check_controller.sh --list` en la Pi muestra
  `/dev/input/event3  Microsoft X-Box 360 pad`. También se añadieron filas para los ejes
  de gatillos (`ABS_Z`/`ABS_RZ`) y la cruceta por sombrero (`ABS_HAT0X/Y`) que usa ese
  mando, y el runner muestra la salida de cada etapa en vivo con `tee` mientras la guarda
  en el log (necesario para el barrido de botones y el apagado del WoL).
  **El barrido interactivo de botones y la reconexión siguen pendientes de que una persona
  pulse los botones en la Pi.**
- Barrido del mando en la Pi (`results/mando-2`, mando en modo XInput como `Microsoft X-Box
  360 pad`): `PASS=19 FAIL=0 SKIP=7` en botones y ejes (A, B, X, Y, LB, RB, Select, Start,
  Mode, L3, R3, gatillos `ABS_Z`/`ABS_RZ`, cruceta `ABS_HAT0X/Y` y los cuatro ejes de sticks).
  La reconexión falló porque el mando es un **GameSir Cyclone Pro** multmodo: al
  desconectarlo y volver a enchufarlo reapareció en modo HID nativo (`3537:1023`, nombre
  `GameSir GameSir-Cyclone Pro`, varias interfaces `event3..event6`) en vez de como
  `Microsoft X-Box 360 pad`, y el script exigía el mismo nombre. Corregido: la reconexión
  espera a ver desaparecer el dispositivo original (ruta+nombre), luego acepta cualquier
  mando que reaparezca (prefiere el mismo nombre) y avisa si cambia la identidad; también
  detecta reconexiones muy rápidas con reutilización de `eventN` usando la desconexión USB
  del kernel. `--list` reconoce el modo GameSir (`/dev/input/event3 GameSir GameSir-Cyclone
  Pro`). Queda repetir la prueba de reconexión con el arreglo.

## Comandos rápidos

```bash
make test                 # builds/tests de los tres componentes + sintaxis + smoke
make phase0-syntax        # bash -n de todos los scripts de fase 0
tests/acceptance.sh       # misma verificación con resumen PASS/FAIL/SKIP
tests/acceptance.sh --quick
```

`make test` compila/prueba menú, servicio y panel, revisa JS y bash, y ejecuta el smoke del
CLI. Si algo falla, el script imprime el resumen `PASS/FAIL/SKIP` y sale distinto de cero.

## Qué se comprueba

- **menú**: `cargo build`/`cargo test`, lógica de pestañas/navegación/transiciones sin ventana,
  modo `--selftest` y export de frames (`menu/out/*.png`) cuando esté disponible.
- **service**: `cargo build`/`cargo test`, JSON de `status`/`games list` con `--root` temporal,
  códigos de salida, redacción de secretos, rotación de 3 copias, cola/reintento y rollback.
- **panel**: `cargo check`/`cargo build` de Tauri, `node --check` del frontend y backend mock
  persistente; la vista de control queda como fase 5.
- **fase 0**: `bash -n` de todos los scripts, `--help`, y `runner/checklist --dry-run` (plan
  sin ejecutar). Los scripts de hardware requieren la Pi, permisos de `input` y, en WoL, la
  BIOS/red; no se ejecutan aquí.
- **fase 3+**: no se implementa; solo documentación y puntos de integración.

## Resultados de esta ejecución (Windows, sin hardware)

| Componente | Build | Tests | Detalle |
| --- | --- | --- | --- |
| `menu` | OK (`cargo build`/`cargo test`; `cargo build --release`) | 18 pass | Sanitización (2) + entrada/sesión/framebuffer/flags sin ventana (16); `--selftest` 52/52; export de 13 PNG 1280x720; ventana real winit/softbuffer: `--frames 30` presentó 30 frames y salió con 0. Backend SDL2: `cargo check --features sdl2` pasa, pero el enlazado en Windows falla por falta de `SDL2.lib`; sin probar en la Pi (ver `docs/SDL2_BACKEND.md`) |
| `service` (`emustreamctl`) | OK (`cargo build`/`cargo test`) | 77 pass | Biblioteca, guardados (3 copias), avisos/cola, emparejamiento, actualizaciones/staging/rollback, energía, WoL/TCP |
| `panel` (Tauri 2) | OK (`cargo check`/`cargo build`/`cargo test`) | 17 pass | Frontend vanilla; argv SSH, parsing JSON, códigos de salida y timeout; mock persistente en `panel/data` cuando no hay Pi; UI validada con mock (12 juegos, filtros, emparejamiento, avisos, control fase 5 deshabilitado); sin hardware real |
| `tests/acceptance.sh` | OK | 18 pass, 0 fail, 0 skip | Incluye smoke con `--root`, par de prueba y 12 juegos sembrados |
| `phase0/runner/checklist --dry-run` | OK | 10 pass, 0 fail, 4 warn, 2 skip, 2 dry-run | Plan de preflight/potencia/mando; Moonlight/WoL se omiten sin host/MAC; INCOMPLETO hasta hardware |

`make test` termina en 0. Las pruebas de hardware (15 min de emuladores, Moonlight, WoL 5/5)
siguen pendientes y deben hacerse en la Pi con el operador; de la Pi solo hay, por ahora, la
toma de contacto de arriba y el plan en seco del repo clonado.

## Criterios de aceptación de esta entrega

1. Los tres componentes compilan (menú y servicio con `cargo build`; panel con `cargo build`
   en `src-tauri`).
2. `cargo test` pasa en menú y servicio, y hay pruebas de lógica del panel cuando aplique.
3. `tests/acceptance.sh` termina en 0 con los FAIL esperados por dependencias externas claras
   (hardware/SSH) como SKIP, no como éxito disfrazado.
4. `emustreamctl --root <tmp> status --json` y `games list --json` devuelven JSON con `ok:true`
   y al menos 12 juegos sembrados.
5. Los scripts de fase 0 pasan `bash -n` y el runner hace `--dry-run` sin errores de shell.
6. No hay secretos reales, ROMs ni BIOS en el repo; los datos de ejemplo son ficticios.

## Pendientes de hardware / spec

- Lista final de juegos, modelo de mando y datos del portátil (spec §10).
- La imagen instalada en la Pi es Raspberry Pi OS Lite de 64 bits (`aarch64`, bookworm); la
  decisión 32 vs 64 para emuladores se toma con la prueba de 15 min, no por la imagen.
- Elección Moonlight Qt/Embedded en fase 0.
- Wake-on-LAN desde apagado con tapa cerrada (5/5) y descarte del WiFi si no funciona.
- Prueba real de emuladores (15 min), audio y temperatura/throttling.
- Streaming (fases 3-5): Wolf/Steam/Eden, despertar, tapa cerrada, control y pantalla en
  directo. Documentado, no implementado en esta entrega.