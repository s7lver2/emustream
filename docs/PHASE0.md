# Fase 0 — pruebas de hardware

Objetivo: comprobar antes de programar lo que es viable en la Raspberry Pi 3B+ con
Raspberry Pi OS Lite, sin instalar el menú ni el servicio. La consola es de 1 GB de RAM;
Nintendo 64 va justa y PS1 necesita PCSX-ReARMed.

> **Hardware real en curso (ver `docs/VERIFICATION.md`).** Los comandos y criterios vienen
> del spec (`spec(1).md`, sección 8). En este PC hay que usar `--dry-run`; la Pi es la que
> ejecuta las pruebas largas. Un `--dry-run` es un plan, no una aprobación. Estado el
> 1 ene 2027: `power` y barrido de botones `controller` aprobados; `emulators` (sesión de
> 15 min), `moonlight` y `wol` siguen pendientes de operador/portátil.

## Qué se incluye

| Archivo | Qué hace |
| --- | --- |
| `check_power.sh` | Temperatura, `get_throttled`, carga de CPU y eventos de alimentación bajo/voltaje |
| `check_controller.sh` | `evtest`, botones/ejes, reconectado y permisos de `/dev/input` |
| `check_moonlight.sh` | Moonlight Qt (fallback Embedded/fkms) contra Sunshine, 720p60 H.264, par de emparejamiento y medición |
| `check_emulators.sh` | RetroArch 32/64 y PCSX-ReARMed, sesiones de 15 min, audio y throttling |
| `runner/checklist` | Orquesta etapas, escribe `results.tsv` y un Markdown por ejecución |

Las pruebas de WoL están en el propio runner (`--stage wol`), no en un script aparte: necesita
el operador apagar/encender el portátil a mano y contar los encendidos.

## Comandos

En la Pi, el repo se clona directamente desde GitHub (`git clone https://github.com/s7lver2/emustream.git ~/emustream`)
y todo se ejecuta desde `~/emustream/phase0`. Actualizar es `git pull --ff-only`; `phase0/results/`
está en `.gitignore`.

Plan sin ejecutar nada:

```bash
cd ~/emustream/phase0
bash runner/checklist --dry-run
```

Plan de una etapa (recomendado en CI o para comprobar la maquinaria sin tocar hardware):

```bash
bash runner/checklist --stage preflight,power,controller --dry-run
```

Ejecución real en la Pi (con operador y, si aplica, emuladores):

```bash
# Potencia y mando
bash runner/checklist --stage power,controller --yes \
  --power-stress 300 --controller-timeout 20

# Moonlight contra Sunshine (necesita host y app de Sunshine)
bash runner/checklist --stage moonlight \
  --host 192.168.1.50 --appid "Emustream" --mode auto --duration 300 --yes

# Wake-on-LAN por cable, 5 intentos desde apagado con tapa cerrada
bash runner/checklist --stage wol --wol-method wired \
  --wol-mac AA:BB:CC:DD:EE:FF --wol-ip 192.168.1.50 \
  --wol-attempts 5 --wol-wait 30 --yes

# Emuladores, 15 min por sesión (necesita ROM y, para PS1, BIOS)
# En una imagen de 64 bits usa --emu-bits 64; no pases --yes si quieres que
# pregunte por audio/velocidad al terminar (parte del criterio).
bash runner/checklist --stage emulators --with-emulators \
  --emu-system n64 --emu-bits 64 --emu-duration 900 \
  --rom ~/roms/juego.n64 --out results/emuladores-n64

bash runner/checklist --stage emulators --with-emulators \
  --emu-system ps1 --emu-bits 64 --emu-duration 900 \
  --rom ~/roms/juego.cue --bios ~/bios/SCPH1001.bin --out results/emuladores-ps1
```

Notas de instalación en la Pi (ver `docs/guia-pi/index.html`, paso 08):

- RetroPie-Setup se instala en `/opt/retropie-setup` y los paquetes por CLI:
  `sudo ./retropie_packages.sh retroarch _auto_`, `lr-pcsx-rearmed`, `lr-mupen64plus-next`,
  `lr-parallel-n64`.
- Para PS1 el core válido es el libretro `lr-pcsx-rearmed` (`pcsx_rearmed_libretro.so`);
  el paquete independiente `pcsx-rearmed` no existe para `rpi3` en RetroPie 4.8.12.
- En la imagen de 64 bits solo hay RetroArch/cores `aarch64`: usar `--emu-bits 64` y anotar
  que falta la pasada de 32 bits (requiere imagen de 32 bits).
- RetroArch y el menú necesitan KMS/DRM libre. Si la imagen trae LightDM/escritorio:
  `sudo systemctl disable --now lightdm && sudo systemctl set-default multi-user.target`
  (libera ~100 MB de RAM y evita `[KMS]: Error when switching mode`).
- El script pasa el core con `-L` y un `--appendconfig` con `video_driver=gl`,
  `audio_driver=alsa`, `video_fullscreen=true`; el kernel KMS (`vc4-kms-v3d`) es el que usa.

`--out DIR` cambia el directorio de resultados (por defecto `phase0/results`). Para no mezclar
ejecuciones, usa un directorio nuevo o borra el anterior.

## Criterios de aceptación (spec)

1. **N64 y PS1**: RetroArch en 32 y 64 bits; PCSX-ReARMed para PS1. 15 minutos por
   configuración a velocidad normal, sin cortes de audio, <60 °C y `throttled 0x0`.
2. **Temperatura y corriente**: `measure_temp` <60 °C y `get_throttled` `0x0` en reposo y
   durante carga; sin under-voltage en el kernel.
3. **Moonlight**: Qt a 720p60 H.264 jugable, RAM suficiente y salida limpia; si falla,
   Embedded con `fkms` también debe superar la prueba.
4. **Wake-on-LAN**: 5/5 desde apagado con tapa cerrada por cable. Por WiFi, si falla se
   descarta y se documenta la alternativa (suspensión y enchufado, si s7 lo acepta).
5. **Mando**: todos los botones/ejes que exponga responden en `evtest` y reconecta después
   de desconectar/reconectar.
6. **Ningún FAIL**: los WARN se documentan y se decide si son aceptables. SKIP/DRYRUN
   significan “no verificado”, no aprobado.

## Resultados de esta máquina (sin Pi)

Ejecución fresca con `--dry-run` y `--out` temporal:

```text
Resultados: PASS=10 FAIL=0 WARN=4 SKIP=2 DRYRUN=2
ESTADO: INCOMPLETO (hay SKIP o DRYRUN)
```

- PASS: sintaxis de los cuatro scripts y del runner, comandos de `awk/sed/grep/date`,
  resultados escribibles.
- WARN: no hay `vcgencmd`, `evtest`, Moonlight ni `etherwake`/`wakeonlan` en este PC; es
  esperable y no invalida la sintaxis.
- DRYRUN: las etapas de potencia y mando se planifican; no se ejecuta nada.
- SKIP: Moonlight y WoL requieren `--host/--appid` y `--wol-mac/--wol-ip`; sin ellos no hay
  qué planificar más allá del mensaje.
- No hay FAIL. La ejecución completa de emuladores solo se activa con `--with-emulators`
  y ROM/BIOS, y requiere la Pi.

Las pruebas individuales también pasan en modo seco:

```bash
bash check_power.sh --dry-run          # PASS 0 / DRYRUN 6
bash check_controller.sh --dry-run     # PASS 0 / DRYRUN 1
bash check_moonlight.sh --dry-run --host 127.0.0.1 --appid test
```

## Cómo se lee un resultado

- **PASS** = la comprobación se ejecutó y cumplió el criterio (o, en dry-run, la sintaxis/plan
  es correcto).
- **FAIL** = se ejecutó y falló, o falta un requisito imprescindible para ejecutar. Un FAIL
  hay que corregirlo o documentar por qué no es aplicable.
- **WARN** = se ejecutó con limitación (por ejemplo, “no parece ARM”); se documenta y se
  decide.
- **SKIP/DRYRUN** = no se ejecutó; no es una aprobación. La fase 0 queda INCOMPLETO hasta
  ejecutarla en hardware.

## Pendientes de la fase 0

- Lista de juegos y ROMs reales (la especificación aún no la tiene).
- Modelo de mando y prueba de reconectado con ese mando concreto.
- Raspberry Pi OS de 32 o 64 bits (se decide en la prueba; el 1 GB favorece 32 bits,
  pero hay que medir).
- Moonlight Qt vs Embedded (se decide con la prueba; el runner permite `--ml-mode`).
- Si WoL por cable no despierta con tapa cerrada: ¿suspender y dejar enchufado? (pregunta
  abierta del spec).
- Prueba de los 15 minutos con ROM/BIOS reales y registro de audio/temperatura.
- Firmas de conformidad de s7 (preparación) y Ella (uso diario).