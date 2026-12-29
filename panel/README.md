# Panel de emustream (Tauri 2 + HTML/CSS/JS vanilla)

Panel de administración del PC Windows: biblioteca de juegos, avisos con línea de
tiempo y acciones, estado de consola/portátil y un placeholder de control en directo
(fase 5, deshabilitado). La frontera con la Raspberry Pi es `emustreamctl` por SSH.

```
panel/
  ui/                  Frontend sin build: index.html, styles.css, app.js
                       dev-mock.js  mock del navegador (solo si no hay Tauri)
                       seed-games.js 12 juegos de ejemplo (generados de proto/games.json)
  src-tauri/           Backend Rust: commands, cliente SSH, mock persistente, tests
    src/main.rs        binario Tauri
    src/lib.rs         runner + registro de comandos
    src/backend.rs     estado, comandos, fallback SSH->mock, tests
    src/mock.rs        mock persistente (12 juegos, 1 aviso, emparejamiento)
    src/model.rs       modelos y errores del contrato
    src/ssh.rs         ejecución de ssh y mapeo de códigos de salida
    icons/icon.ico     icono 32x32 (PNG dentro de ICO)
  data/                Creado en ejecución: mock_state.json, ui_state.json
  config.json          host/usuario SSH por defecto (sin secretos)
```

## Build y pruebas (sin Tauri CLI)

No hace falta `tauri` CLI para compilar: `cargo build` compila el binario y `cargo test`
las pruebas de lógica. El CLI solo lo necesitan `tauri dev` / `tauri build` (bundle).

```bash
cd panel/src-tauri
cargo check
cargo build
cargo test
```

Salida esperada: `Finished dev profile` en check/build y `17 passed; 0 failed` en test.
Si el CLI no está instalado y quieres desarrollar con recarga en vivo:

```bash
cargo install tauri-cli --version "^2"
tauri dev
```

El bundle está desactivado en `tauri.conf.json` (`bundle.active` va ahí; no se repite en
`Cargo.toml`), así que `cargo build` no intenta empaquetar ni pedir clave de firmado.
Icono: `icons/icon.ico` (ICO con PNG 32x32).

Variables de entorno:

| Variable | Valor por defecto | Función |
| --- | --- | --- |
| `EMUSTREAM_PI_HOST` | `pi` (o `panel/config.json`) | Host de la Pi por SSH |
| `EMUSTREAM_PI_USER` | `emustream` | Usuario SSH |
| `EMUSTREAM_MOCK` | `0` | `1`/`true` fuerza el mock local |
| `EMUSTREAM_DATA_DIR` | `panel/data` (o cerca del ejecutable) | Datos persistentes |

## Qué es real y qué es mock

**Real (código, no hardware en este entorno):**

- Ejecuta `ssh -o BatchMode=yes -o ConnectTimeout=4 -o StrictHostKeyChecking=accept-new emustream@pi emustreamctl <cmd> --json`.
- Parsea el envelope JSON (`ok`/`data`/`error`) y traduce códigos de salida 2/3/4/5/6/70 a
  errores con código ASCII (`usage_error`, `not_paired`, `dependency_unavailable`,
  `state_conflict`, `validation_error`, `internal_error`).
- Si SSH no se puede ejecutar/timeout, cae al mock y la UI muestra `DEMO`.
- Abre terminal SSH con `wt.exe ssh emustream@pi` (fallback a `ssh`).
- Persiste biblioteca, avisos y cursor en `panel/data/mock_state.json` / `ui_state.json`
  cuando está en modo mock; en modo real la biblioteca/avisos salen de `emustreamctl` y
  solo el cursor de UI se local (`ui_state.json`).

**Mock persistente (`panel/data/mock_state.json`, marcado DEMO):**

- 12 juegos sembrados desde `proto/games.json` (sin ROMs/BIOS), 1 aviso
  «No encuentro el portátil» con línea de tiempo, portátil inicialmente sin respuesta.
- `Añadir`/`Quitar` juego, `Despertar portátil`, `Marcar resuelto`, cursor y emparejamiento
  (código de 6 dígitos, 120 s) persisten entre reinicios.
- Marca `demo: true` / `mode: "mock"` en `status` y pinta la etiqueta `DEMO · mock local`.
- En demo el mock permite leer/escribir aunque no esté emparejado (para poder probar la
  UI); en modo real, sin emparejamiento los comandos restringidos devuelven `not_paired`.
- `Abrir terminal SSH` no abre nada en demo (solo devuelve el comando y una nota).

**Fase 5:** `Tomar el control` y `Terminar control` están deshabilitados; el comando
`take_control` devuelve `available: false, phase: 5`. La vista existe para no romper la
navegación.

## Contrato asumido de `emustreamctl` (pendiente de ajuste con el servicio real)

El servicio (`service/`) todavía no implementa todos estos subcomandos, así que el panel
define estas formas de respuesta y las acepta con variaciones (`data.games|items`, array
directo, etc.):

- `status --json` → `data`: `pi_online`, `pi_temp_c`, `throttled`, `menu_version`,
  `paired`, `laptop_reachable`, `current_game`, `updates_pending`.
- `games list --json` → `data.games` (o array): `id, name, system, system_short, source
  (console|laptop), emulator, cover, path, enabled`.
- `games add --name --system --source --json` → `data` con el juego creado.
- `games remove --id N --json` → `data.removed`.
- `alerts list --since N --json` → `data.alerts` + `data.cursor`.
- `alerts resolve --id N --json` → `data.alert`.
- `wake --method both --json` → `data.attempts`, `latency_ms`, `message`.
- `pair status|generate|approve --code ... --json` → `data.paired/fingerprint/code`.

Si el servicio real usa otras claves, hay que ajustar `backend.rs` (`games_from_data`,
`alerts_from_data`, `status_from_data`).

## Pruebas incluidas (`cargo test`, 17)

- Argv real de SSH (`emustreamctl status --json`, `BatchMode`, usuario/host) con un `ssh`
  falso `.bat`.
- Parseo de envelope y formas array/objeto.
- Códigos 3 → `not_paired`, 4 → `dependency_unavailable`, 6 → `validation_error`.
- Timeout del cliente SSH.
- Mock: 12 juegos + 1 aviso, añadir/quitar con persistencia en disco, duplicados y
  validaciones, resolver aviso y cursor, despertar portátil, flujo de emparejamiento
  (código inválido/caducado), control fase 5, normalización de estado UI y mapeo de
  códigos de salida.

## Probar la UI sin Tauri

`panel/ui` es estático; sirve la carpeta y abre `http://localhost:8080/`:

```bash
cd panel/ui && python -m http.server 8080
```

Si no hay Tauri (o abres `index.html` con `file://`), `dev-mock.js` activa un mock en
`localStorage` con los mismos datos de demostración (12 juegos, 1 aviso, emparejamiento
inicial no hecho). Ese mock solo existe fuera de la app Tauri.

## Pendientes y notas

- Sin Raspberry/portátil conectados no se puede verificar el SSH real ni el despertar
  real; el fallback a mock es la ruta probada aquí.
- La carátula se guarda como ruta/texto (no se copia binarios): en uso real la Pi debe
  tener el archivo en la partición de datos. Los navegadores no exponen la ruta completa
  de un archivo arrastrado: el campo rellena el nombre y hay que escribir la ruta en la Pi.
- El panel no envía logs todavía (sanitización de logs es fase 2 del servicio, fuera de
  este entrega).
- El respaldo de guardados al PC de administración no se implementa en el panel.
- Control en directo y toma de control: fase 5, deliberadamente deshabilitados.