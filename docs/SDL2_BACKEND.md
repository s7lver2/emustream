# Backends de ventana del menú (escritorio y SDL2/KMSDRM)

El menú (`menu/`) tiene **dos backends de ventana** que comparten toda la lógica:

```
menu/src/
├── app/
│   ├── session.rs   Session: AppCore + Assets + Framebuffer + entrada + reloj
│   ├── window.rs    backend de escritorio: winit 0.30 + softbuffer (por defecto)
│   └── sdl.rs       backend SDL2 (KMSDRM en la Pi y también escritorio): #[cfg(feature = "sdl2")]
├── core/            motor, estados, entrada abstracta (Input, Key, InputMap, AxisLatch)
└── render/          ui.rs (render_screen) + assets + framebuffer 1280x720 RGBA8
```

`Session` no conoce ninguna ventana: concentra el `AppCore`, los assets, el `Framebuffer`
1280x720, el reloj y la traducción de teclas/botones/ejes a `Input`. Los backends solo crean
la ventana, leen eventos, llaman a `Session::tick`/`Session::render` y presentan el
framebuffer. Por eso la lógica (navegación, mando, apagado, animación, `dirty`) se prueba con
`cargo test` sin abrir ventana.

La elección del backend es **en tiempo de compilación**:

| Compilación | Backend | Uso |
| --- | --- | --- |
| `cargo build --release` (por defecto, sin features) | winit + softbuffer (`app/window.rs`) | Escritorio Windows/Linux/macOS con sesión gráfica; pruebas y desarrollo |
| `cargo build --release --features sdl2` | SDL2 (`app/sdl.rs`) | Raspberry Pi OS Lite sin escritorio (`SDL_VIDEODRIVER=kmsdrm`); también funciona en escritorio con SDL2 |

El build por defecto **no enlaza SDL2**: la dependencia `sdl2 = "0.39"` es opcional
(`[features] sdl2 = ["dep:sdl2"]`).

## Cómo se dibuja

1. `render::ui::render_screen` pinta el estado actual en un `Framebuffer` de 1280x720 con
   píxeles RGBA8 (`px: Vec<u8>`, 4 bytes por píxel).
2. **winit + softbuffer**: el framebuffer se convierte a `u32` con formato `0x00RRGGBB`
   (`present_framebuffer_argb`) y se escala por vecino más cercano al tamaño físico de la
   ventana (si la ventana es 1280x720 no hay escalado). Se redimensiona la superficie al
   cambiar el tamaño, se ignora el caso minimizado (tamaño 0) y se presenta tras
   `pre_present_notify()`.
3. **SDL2**: se sube el framebuffer tal cual a una textura *streaming* `RGBA32` de 1280x720
   (`texture.update(None, &fb.px, 1280 * 4)`) y el renderer la copia y escala al panel con
   `canvas.copy` + `canvas.present()`. En la Pi el framebuffer interno siempre es 1280x720 y
   la salida real es la resolución del panel (por eso se escala).
4. **Bucle eficiente**: con animación (pantalla de preparación `Wake` o transición de
   0,22 s) se repinta a ~30 fps (`FRAME_INTERVAL = 33 ms`). En reposo no se repinta: el bucle
   duerme hasta 1 s (winit) o 0,5 s (SDL2) solo para revisar si cambió el minuto del reloj.
   Una pulsación marca `dirty` y fuerza un frame inmediato. El teclado ignora la repetición
   automática (una pulsación = una acción).

## Controles

### Teclado (ambos backends)

| Tecla | `Key` lógico | `Input` / efecto |
| --- | --- | --- |
| Flechas ↑ ↓ ← → | `Up/Down/Left/Right` | Navegación |
| `Z`, `Intro`, `Enter` (numérico), `Espacio` | `Z` / `Enter` / `Space` | `A` (aceptar) |
| `Retroceso`, `Escape` | `Backspace` / `Escape` | `B` (volver) |
| `X` | `X` | Botón X (ayuda/avisos según pantalla) |
| `Y` | `Y` | Botón Y |
| `Q` / `E` | `Q` / `E` | Pestaña anterior / siguiente |
| `M` | `M` | `Menu` (menú de apagado) |
| `S` | `S` | `Select` |
| `P` | `P` | `Pause` |
| `R` | `R` | `Start` |
| `F10` | `F10` | Cerrar la ventana desde cualquier pantalla |

Salida limpia (código 0): cerrar la ventana, `F10` siempre, `Escape` cuando la pantalla es
`Inicio` (en el resto de pantallas `Escape` es «volver», `B`) y cuando el motor confirma el
apagado (`power_off` o `running == false`, también en modo demo).

### Mando (`SDL_GameController`)

El backend SDL2 abre el primer mando que SDL reconoce como `GameController` (base de mapeos
incluida en SDL2; los mandos desconocidos se pueden añadir con `SDL_GAMECONTROLLERCONFIG`).
Los índices son los de `SDL_GameControllerButton` y coinciden con
`InputMap::gamepad_button`:

| Índice SDL | Botón (`sdl2::controller::Button`) | `Input` |
| --- | --- | --- |
| 0 | `A` | `A` (aceptar) |
| 1 | `B` | `B` (volver) |
| 2 | `X` | `X` |
| 3 | `Y` | `Y` |
| 4 | `Back` | `Select` |
| 5 | `Guide` | `Menu` |
| 6 | `Start` | `Menu` |
| 7, 8 | `LeftStick`, `RightStick` | `Pause` |
| 9 | `LeftShoulder` | `Q` |
| 10 | `RightShoulder` | `E` |
| 11 | `DPadUp` | `Up` |
| 12 | `DPadDown` | `Down` |
| 13 | `DPadLeft` | `Left` |
| 14 | `DPadRight` | `Right` |
| otros | `Misc1`, `Paddle*`, `Touchpad` | sin acción |

Ejes: `LeftX` (eje 0) → izquierda/derecha y `LeftY` (eje 1) → arriba/abajo con umbral 0,6 y
zona muerta de liberación 0,35 (`AxisLatch`): un empuje continuo mueve una sola vez; hay que
soltar (o cruzar en dirección contraria) para repetir. El resto de ejes se ignoran.

Al conectar un mando reconocido se usa el mapa de mando; al desconectarlo se vuelve al mapa
de teclado. La cabecera muestra «Mando conectado» si hay mando abierto y «Conecta tu mando»
si el backend SDL2 no ve ninguno (el teclado sigue funcionando). En el backend de escritorio
la cabecera muestra siempre mando conectado (es un equipo de pruebas).

## Compilar y ejecutar en Raspberry Pi OS Lite

En la Pi el repo se clona directamente:

```bash
git clone https://github.com/s7lver2/emustream.git ~/emustream
cd ~/emustream            # actualizar más tarde: git pull --ff-only
```

Paquetes necesarios (Raspberry Pi OS Lite, 32 o 64 bits):

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libsdl2-dev libudev-dev
# Rust: https://rustup.rs (o el paquete rustc/cargo de la distro si es reciente)
```

Compilación y pruebas en la Pi (dentro de `~/emustream/menu`):

```bash
CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 cargo test --features sdl2
CARGO_BUILD_JOBS=2 cargo build --release --features sdl2 # binario con backend SDL2
cargo build --release                 # build por defecto (winit/softbuffer), sigue verde
```

En la Pi 3B+ (1 GB de RAM) **no conviene dejar los 4 núcleos ni lanzar el test y el build a la
vez**: varios `rustc` (sobre todo `image`/`rav1e`/`winit`) llenan la swap y la Pi, incluido el
WiFi/SSH, parece colgarse unos minutos. `CARGO_BUILD_JOBS=2` (o `1`) y
`CARGO_PROFILE_DEV_DEBUG=0` evitan el thrashing; si el enlazado LTO del release aprieta, usa
`CARGO_PROFILE_RELEASE_LTO=off` o prueba antes el binario de debug (`cargo build --features sdl2`).

El crate `sdl2` usa `pkg-config`/`libsdl2-dev` para enlazar SDL2 del sistema (no se compila
SDL2 embebido). `libudev-dev` hace falta para la detección de mandos/entrada de SDL2.

### Arranque en KMSDRM (sin X11/Wayland)

```bash
export SDL_VIDEODRIVER=kmsdrm
export SDL_AUDIODRIVER=dummy        # el menú v1 no reproduce audio; evita errores de ALSA
./target/release/emustream-menu --fullscreen   # o sin --fullscreen: con kmsdrm ya es pantalla completa
```

- Con `SDL_VIDEODRIVER=kmsdrm` el backend fuerza ventana a pantalla completa (no hay gestor
  de ventanas) y escala el framebuffer 1280x720 al panel conectado por HDMI.
- `SDL_AUDIODRIVER=dummy` evita que SDL2 intente abrir ALSA/PulseAudio, que no existe en Lite.
- KMSDRM necesita que el firmware/overlay de vídeo exponga DRM/KMS (`vc4-kms-v3d` en
  `config.txt`, nodo `/dev/dri/card0`) y ser dueño del dispositivo DRM: no debe haber otra
  sesión gráfica o consola compitiendo por el *master*. Si el arranque falla, revisar
  `dmesg`, `ls -l /dev/dri/` y probar el driver con `SDL_VIDEODRIVER=kmsdrm` en el log que
  imprime el menú (`SDL2: driver de vídeo «...»`).
- Driver por defecto en escritorio: si no se exporta `SDL_VIDEODRIVER`, SDL2 elige
  `windows`/`x11`/`wayland`; la ventana se abre centrada a 1280x720 y `--fullscreen` la pone
  a pantalla completa. `--frames N` funciona igual en ambos backends.

### Permisos

El usuario que ejecuta el menú (p. ej. `emustream`) debe poder leer la entrada y abrir DRM:

```bash
sudo usermod -aG input,video,render emustream
# cerrar sesión y volver a entrar (o reiniciar) para aplicar los grupos
id emustream
ls -l /dev/dri/card0 /dev/input/event*   # deben ser accesibles por grupo
```

- `input`: teclado y mando (evdev). SDL2 lee el teclado de la consola por evdev en KMSDRM.
- `video` y `render`: nodos `/dev/dri/card*` y `/dev/dri/renderD*` (KMSDRM).
- El servicio `emustreamctl` no necesita estos grupos; solo el proceso del menú.

### Variables de entorno útiles

| Variable | Valor | Efecto |
| --- | --- | --- |
| `SDL_VIDEODRIVER` | `kmsdrm` (Pi Lite), vacío en escritorio | Driver de vídeo de SDL2 |
| `SDL_AUDIODRIVER` | `dummy` | Evita inicializar audio inexistente |
| `SDL_GAMECONTROLLERCONFIG` | mapeo `SDL_GameControllerDB` | Añadir mandos no reconocidos |

## Verificación realizada (estado real)

Hecho en Windows (sin Raspberry Pi ni mando físico):

- `cargo test` (build por defecto): **18 tests OK** (los 2 de sanitización + 16 nuevos de
  `InputMap`/`Key`/`AxisLatch`, `Session` con teclado/mando/ejes/apagado/animación, parseo de
  flags y conversión/escalado del framebuffer).
- `cargo run -- --selftest`: **52/52** comprobaciones; `--export-frames <dir>`: **13 PNG
  1280x720**; `cargo build --release` por defecto: OK.
- `cargo run -- --frames 30`: abre la ventana real con winit/softbuffer, presenta 30 frames y
  sale con código 0 (`modo humo: 30 frames presentados en la ventana (1280x720)`). Flags
  inválidos (`--frames 0`, `--frames abc`, opción desconocida) salen con código 1 y mensaje
  legible.
- `cargo check --features sdl2 --all-targets --offline`: **la comprobación de tipos pasa**
  (incluido `app/sdl.rs` contra la API de `sdl2 0.39`), pero el enlazado en Windows falla con
  `LINK : fatal error LNK1181: no se puede abrir el archivo de entrada 'SDL2.lib'` porque
  este equipo no tiene SDL2 para MSVC instalado. Por eso los tests con `--features sdl2` no
  se pudieron ejecutar aquí.

**No probado en hardware**: ejecución real con KMSDRM, escalado al panel HDMI, mando físico
por evdev/USB/Bluetooth, permisos de grupos, arranque automático por systemd. Todo eso debe
validarse en la Pi con el operador.

## Límites conocidos

- El render es por software (1280x720 RGBA) y se escala con vecino más cercano: en paneles
  1080p/4K se verá algo pixelado; es intencional para no gastar CPU/GPU en la Pi 3B+.
- El menú v1 no reproduce audio; `SDL_AUDIODRIVER=dummy` es suficiente.
- Solo se usa un mando a la vez (el primero reconocido por `SDL_GameController`); no hay
  hot-swap de teclado/mando más allá de abrir/cerrar el primer mando.
- En KMSDRM no hay cursor de ratón ni interacción con ratón; el cursor se oculta en ambos
  backends.
- `--frames N` (modo humo) tiene un tope de 20 s: si no se presentan N frames (ventana
  minimizada/oculta, sin sesión gráfica), devuelve error legible en vez de colgarse.
- El backend SDL2 no se ha enlazado en este equipo (ver arriba); cualquier fallo de API de
  enlazado o de runtime en la Pi debe corregirse allí con `cargo build --release --features sdl2`.
- La lógica de juego/emuladores, streaming y apagado real del sistema siguen siendo del
  servicio (`emustreamctl`); el menú solo confirma la acción y cierra la ventana.

## Qué falta probar en la Raspberry Pi

1. Compilar con `cargo build --release --features sdl2` en Pi OS Lite (32 y 64 bits).
2. Arrancar con `SDL_VIDEODRIVER=kmsdrm SDL_AUDIODRIVER=dummy` y comprobar que la imagen
   sale por HDMI a pantalla completa y sin tearing apreciable.
3. Verificar el mapeo real del mando (botones, cruceta, stick, umbral) y que aparece
   «Mando conectado»; probar conexión en caliente.
4. Verificar permisos con el usuario final (`input`, `video`, `render`) y el arranque sin
   escritorio (consola/servicio).
5. Medir uso de CPU/RAM en reposo y durante la pantalla de preparación (debe dormir en
   reposo, sin busy-loop).
