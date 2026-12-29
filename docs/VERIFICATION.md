# Verificación de entrega

Este documento explica cómo se verifica emustream **sin hardware real** y qué queda pendiente
para la Raspberry Pi / el portátil. La ejecución de fases 0, 3 y 4 requiere el equipo físico;
no se declara aprobado nada que no se haya ejecutado.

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

`make test` termina en 0. No se ejecutó nada en la Raspberry Pi ni contra el portátil:
las pruebas de hardware (15 min de emuladores, Moonlight, WoL 5/5) siguen pendientes y
deben hacerse en la Pi con el operador.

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
- Raspberry Pi OS 32/64 bits y elección Moonlight Qt/Embedded en fase 0.
- Wake-on-LAN desde apagado con tapa cerrada (5/5) y descarte del WiFi si no funciona.
- Prueba real de emuladores (15 min), audio y temperatura/throttling.
- Streaming (fases 3-5): Wolf/Steam/Eden, despertar, tapa cerrada, control y pantalla en
  directo. Documentado, no implementado en esta entrega.