# Arquitectura de emustream

## Componentes

```
                 ┌──────────────────────────────┐
   tele HDMI ──▶ │ Raspberry Pi 3B+ (1 GB RAM)  │◀── Wi-Fi / cable ──▶ Portátil Pop!_OS
                 │  menú Rust (winit/softbuffer)│     (juegos PC, streaming)
                 │  servicio Rust (emustreamctl)│
                 │  guardados, cola avisos,     │
                 │  actualizaciones, energía    │
                 └──────────────┬───────────────┘
                        SSH/WoL/local │
                                    ▼
                 ┌──────────────────────────────┐
                 │ PC Windows (Tauri panel)     │
                 │  biblioteca, avisos, SSH,    │
                 │  despertar, actualizaciones  │
                 └──────────────────────────────┘
```

- **Menú**: Rust, sin navegador. En escritorio usa `winit` + `softbuffer` (build por defecto)
  para poder ejecutarse/probarse en este equipo; para Raspberry Pi OS Lite hay un backend
  SDL2 opcional (`--features sdl2`, `SDL_VIDEODRIVER=kmsdrm`) que comparte la misma sesión
  (lógica, entrada y dibujo) y solo cambia ventana/presentación; ver `docs/SDL2_BACKEND.md`.
  1280x720 virtual, escala al tamaño de tele, fullscreen. Entrada: mando SDL/gamepad + teclado
  para pruebas.
  Estado: home, pair, wake, play, error, no-console, control (fase 5). Datos: `proto/games.json`
  o biblioteca local; guardados vía `emustreamctl`; avisos con cola y sanitización.
- **Servicio**: Rust, binario CLI `emustreamctl` y daemon opcional. Gestiona biblioteca,
  guardados (3 copias + respaldo al PC admin), avisos (cola/reintento/sanitización),
  despertar (WoL), energía, actualizaciones (staging/rollback) y emparejamiento. Es la
  única capa que toca el sistema/emuladores.
- **Panel**: Tauri 2 en Windows. Frontend vanilla HTML/CSS/JS (sin build step) replicando el
  mockup; backend Rust en `src-tauri` con comandos que SSHean a la Pi (`emustreamctl`), abren
  terminal SSH, envían WoL y gestionan configuración/emparejamiento. La vista de control
  en directo es fase 5; en v1 aparece deshabilitada o como placeholder.
- **Fase 0**: scripts bash para Raspberry Pi OS Lite: emuladores/retroarch, temperatura y
  throttling, Moonlight/Sunshine (solo prueba), Wake-on-LAN desde apagado con tapa cerrada,
  `evtest` del mando. Checklist con criterios de aceptación del spec.
- **Scripts**: instalación del servicio, actualización con backup/rollback, copia/rotación
  de guardados, sanitización de logs.

## Flujo de jugar

1. Ella enciende la tele y la consola; el menú arranca solo (systemd, reinicio automático
   si falla; propuesta).
2. Sin mando, el menú muestra emparejado; con mando, detecta botones o usa cuestionario
   genérico («pulsa el botón de abajo»; abajo acepta, derecha vuelve).
3. Selecciona juego. Si es consola, el servicio lanza emulador y guardado automático. Si es
   de portátil, el servicio despierta el portátil (WoL/cable), espera y lanza; si no
   responde, el menú ofrece «Probar otra vez»/«Pedir ayuda».
4. Pausa al quedarse sin batería; `Select`+`Start` sale; guardados automáticos. Si hay fallo,
   el menú muestra error y `A Enviar aviso`; el aviso se sanitiza y se envía al PC; si el PC
   está apagado, cola/reintento.
5. Apagar desde el menú (anidado, confirmación) → `systemctl poweroff`; la tele se apaga por
   HDMI-CEC si está disponible.

## Flujo de administración

1. s7 abre el panel Tauri en el PC Windows; empareja con la Pi (clave SSH/token).
2. Biblioteca: añade juego/carátula (arrastrar o ruta), quita; el servicio valida y copia
   metadatos. La v1 no instala juegos desde el portátil; los juegos de PC se gestionan en el
   portátil/Steam y el panel los registra.
3. Avisos: el panel poll `alerts list --since`; ve el incidente, la línea de tiempo y acciones
   (despertar, terminal SSH, marcar resuelto; control en directo fase 5).
4. Guardados: lista/copia/restaura copias; backup al PC de administración (nunca al portátil).
5. Actualizaciones: `update apply` con staging y rollback; el script conserva versión anterior.
6. SSH/terminal: el panel abre Windows Terminal con `ssh` al usuario `emustream`; no se
   expone nada al exterior.

## Mapa de fases

| Fase | Entregable | Estado en este repo |
| --- | --- | --- |
| 0 | Pruebas de hardware | `phase0/` scripts + checklist (ejecutar en Pi) |
| 1 | Menú, emparejado, botones, pausa, partidas, apagar | `menu/` + `service/` core |
| 2 | Biblioteca, guardados, avisos, SSH, actualizaciones | `panel/` + `service/` |
| 3 | Streaming manual (Wolf/Steam/Eden) | documentación + puntos de integración, no código |
| 4 | Streaming sin ayuda (encendido, tapa, apagado) | documentación/riesgos |
| 5 | Extras (estado, descargas, instalación remota, control, pantalla) | placeholders/fase 5 |

## Rendimiento y memoria (1 GB)

- Menú sin navegador/Electron; textos y carátulas cargadas una vez; sin efectos pesados.
- Resolución interna 1280x720; escalar al panel; no renderizar a la resolución nativa si es
  muy alta. El mockup es 1280x720; el panel 1280x800.
- El servicio no corre en el mismo hilo que el dibujo; operaciones largas (backup/update)
  con estado y progreso, no bloquean el menú.
- Guardados: rotar 3 copias, no comprimir a toda costa; medir espacio antes de backup.
- Portátil con tapa cerrada: vigilar temperatura; el apagado automático es propuesta y se
  configura (10 min tras salir del juego, nunca si lo encendió s7).

## Seguridad

- SSH por clave; usuario sin privilegios; sudo por allowlist para actualización/apagado.
- Sin puertos entrantes en el router; todo en LAN. TLS/certificado fijado es propuesta.
- Sanitizar logs antes de enviar; nunca enviar contraseñas/claves WiFi/tokens.
- Emparejamiento explícito antes de aceptar órdenes; el panel no controla la consola si no
  está emparejado.
- El respaldo de guardados va al PC admin, nunca al portátil.

## Lo que NO se implementa en esta entrega

- Streaming real (Moonlight/Sunshine/Wolf/Steam/Eden), transmisión de imagen, control remoto
  y vista en directo: fases 3-5. Se documentan riesgos y se dejan comandos/placeholders.
- Instalación remota por comando/URL: fase 5; v1 limitada a biblioteca/avisos/SSH/actualizaciones.
- BIOS/juegos con licencia: no se descargan ni distribuyen.