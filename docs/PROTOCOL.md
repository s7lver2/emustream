# Contrato `emustreamctl` y protocolo entre la consola y el PC

## Principios

- Una sola frontera: el binario `emustreamctl` instalado en la Pi (`/usr/local/bin/emustreamctl`).
  El menú lo ejecuta en localhost; el panel lo ejecuta por SSH (`ssh emustream@pi
  emustreamctl ...`). No hay puertos entrantes abiertos al router.
- JSON en stdout, una línea, con `ok` booleano. Errores esperados con código de salida
  distinto de 0; `stderr` solo para diagnóstico técnico.
- Todo texto de usuario en español. Los identificadores y nombres de campo son ASCII.
- El panel y el menú no conocen la ruta interna de los archivos: piden intenciones
  (`launch`, `add`, `backup`) y el servicio los resuelve.

## Configuración

`/etc/emustream/config.toml` (editable por s7 por SSH):

```toml
[pi]
hostname = "raspberrypi"
user = "emustream"
data_dir = "/var/lib/emustream"

[panel]
admin_pc = "windows-pc.local"
backup_uri = "smb://admin-pc/share/emustream-saves"   # opcional; nunca el portátil
wake_timeout_s = 60
update_channel = "stable"

[audio]
backend = "hdmi"          # hdmi | analog
volume_pct = 60
```

El archivo de WiFi y las contraseñas no viven en este archivo; el servicio los lee de las
rutas del sistema y los sanitiza antes de enviarlos.

## Códigos de salida

| Código | Significado |
| --- | --- |
| 0 | OK |
| 2 | Uso incorrecto / comando desconocido |
| 3 | No emparejado o no autorizado |
| 4 | Dependencia no disponible (portátil apagado, servicio caído, falta emulador) |
| 5 | Conflicto de estado (ya está jugando, guardado en uso, etc.) |
| 6 | Validación de datos (juego/guardado inválido) |
| 70 | Error interno |

## Formato de respuesta

Éxito:

```json
{"ok":true,"data":{...},"ts":"2026-12-26T13:15:00+01:00"}
```

Error:

```json
{"ok":false,"error":{"code":"laptop_unreachable","message":"El portátil no respondió","retryable":true},"ts":"..."}
```

## Comandos core

### `status`

```bash
emustreamctl status --json
```

Data: `pi_online`, `pi_temp_c`, `throttled`, `menu_version`, `paired`, `laptop_reachable`,
`current_game`, `save_dir`, `updates_pending`.

### `games`

```bash
emustreamctl games list --json
emustreamctl games add --name "Nuevo" --system "NES" --source console --path "/games/nes/nuevo.nes" --cover cover.png --json
emustreamctl games remove --id 12 --json
```

- `list`: id, name, system, source (`console`/`laptop`), path, cover, added_at, enabled.
- `add`: valida extensión/ubicación, genera id, copia metadatos y carátula a
  `/var/lib/emustream/library/`; no copia el juego si el origen no está en la partición de
  datos. La imagen no incluye juegos licenciados.
- `remove`: desactiva y elimina metadatos/carátula; no borra guardados salvo `--yes`.

### `launch`

```bash
emustreamctl launch --game 7 --json
```

- Si `source=console`: prepara el emulador, carga el juego, devuelve `{"launch_id":...}`.
- Si `source=laptop`: envía despertar al portátil, espera hasta `wake_timeout_s` y solo entonces
  lanza el streaming/resolución; si no responde, salida 4 y error `laptop_unreachable`.
- Si ya hay una partida activa: salida 5 (`already_running`) salvo `--force`.

### `saves`

```bash
emustreamctl saves list --game 3 --json
emustreamctl saves backup --game 3 --json
emustreamctl saves copy --game 3 --from current --to prev-1 --json
emustreamctl saves restore --game 3 --from prev-1 --json
```

- Guardados automáticos: el emulador escribe en el directorio de datos; el servicio rota
  tres copias (`current`, `prev-1`, `prev-2`) antes de cada guardado nuevo o al cambiar de
  juego, según lo permita el emulador.
- PS1: memory card y cambio de disco se gestionan en el emulador; el servicio expone
  `saves list` con la tarjeta y los discos detectados, no los reescribe.
- Respaldo al PC de administración: `saves backup` usa `backup_uri`; si no está configurada
  o falla, salida 4 y no sobrescribe lo local. Nunca al portátil.
- La partición/carpeta de guardados es aparte del sistema; la actualización no la formatea.

### `alerts`

```bash
emustreamctl alerts list --since 0 --json
emustreamctl alerts send --game 7 --kind laptop_unreachable --message "..." --logs logs.txt --json
emustreamctl alerts resolve --id <id> --json
```

Flujo:

1. El menú crea un aviso local y lo intenta enviar al PC por SSH (`emustream-panel alert
   add --json`) o por el canal configurado.
2. Si el PC no está disponible, el servicio escribe la cola en
   `/var/lib/emustream/queue/<epoch>-<id>.json` y reintenta cada 60 s (máx. mientras el
   menú esté activo; el panel también puede drenarla al conectar).
3. El panel poll `alerts list --since <cursor>` cada 30 s; muestra avisos nuevos y permite
   `resolve`.
4. Logs: el menú/service adjunta el extracto necesario (era del juego, señal de despertar,
   timeout, acción de la usuaria) y sanitiza contraseñas, claves WiFi, tokens y URLs con
   credenciales antes de enviar. Si no se puede sanitizar, no se envía: se guarda local y
   se avisa a s7 por otra vía.

### `wake`

```bash
emustreamctl wake --method both --json
```

- `both`: prueba cable/ethernet y luego WiFi; IP fija en el cable directo (propuesta).
- Usa Wake-on-LAN (magpacket) si la BIOS/red lo permite; si desde apagado el WiFi no
  funciona y la BIOS no despierta por cable, devuelve 4 con `wake_unavailable`.
- El panel puede despertar el portátil desde Windows también; el resultado se registra.

### `power`

```bash
emustreamctl power shutdown --json
emustreamctl power reboot --json
```

- `shutdown` usa `systemctl poweroff`; el menú muestra «Apagando...» y cierra.
- Solo desde el menú local o panel autorizado; no por SSH sin emparejamiento.

### `update`

```bash
emustreamctl update check --json
emustreamctl update apply --json
emustreamctl update rollback --json
```

- `apply`: guarda la versión actual en `previous`, baja la nueva a un staging, ejecuta la
  comprobación, y solo entonces activa. Si falla, rollback automático y salida 4/70.
- No toca `/var/lib/emustream/saves`, la biblioteca de juegos ni la configuración de usuario.
- El panel puede lanzar esto por SSH; el script conserva versión anterior (propuesta del spec).

### `pair`

```bash
emustreamctl pair generate --json       # imprime clave pública/código de una vez
emustreamctl pair approve --token "<code>" --pubkey "..." --json
emustreamctl pair status --json
```

- Sin emparejamiento solo `pair generate/approve/status` y `status` (no autorizado en el resto).
- El panel guarda el token/clave en su configuración local; la Pi guarda el hash y la clave
  del PC. TLS con certificado fijado es propuesta; v1 usa SSH.

## Errores comunes

| Código | Cuándo | Retry |
| --- | --- | --- |
| `laptop_unreachable` | Despertar/timeout sin respuesta | Sí, con backoff; avisar |
| `not_paired` | Comando restringido sin emparejar | No; emparejar |
| `save_conflict` | Guardado abierto/otro proceso | No; cerrar emulador |
| `update_failed` | Fallo de prueba tras aplicar | Sí; rollback |
| `permission_denied` | s7 no autorizado | No |

## Seguridad y privacidad

- SSH por clave, sin contraseñas; usuario `emustream` sin privilegios, sudo solo para
  servicios específicos (actualización/apagado) con allowlist.
- Sin puertos abiertos en el router; conexiones salientes SSH/WoL solo a la red local.
- Sanitización de logs antes de enviar: `password`, `passwd`, `secret`, `token`, `key`,
  SSID/PSK, URLs con userinfo. Se reemplaza por `[redacted]` y se cuenta el número de
  reemplazos.
- El respaldo de guardados va al PC de administración, nunca al portátil.
- Los logs no incluyen juegos/BIOS con licencia ni contraseñas del portátil.