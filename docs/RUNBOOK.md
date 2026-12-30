# Runbook operativo

Rol: **s7** prepara, administra y arregla; **Ella** juega y apaga. La consola no sale de
casa y Ella no juega mientras s7 trabaja con el portátil. Todo es LAN; no se abren puertos
en el router ni se usa la WAN para el panel.

## 1. Encendido y uso diario

1. Ella enchufa la consola y la tele. El menú arranca solo; si falla, se reinicia con
   systemd (propuesta) o ella reinicia la consola.
2. Sin mando, el menú muestra la pantalla de emparejado. Con mando, detecta botones o usa
   el cuestionario genérico: “pulsa el botón de abajo”; **abajo acepta, derecha vuelve**.
3. Selecciona juego. Consola: emulador y guardado automático. Portátil: el servicio intenta
   despertarlo por cable y luego WiFi; si no responde, el menú ofrece “Probar otra vez” o
   “Pedir ayuda”.
4. Pausa cuando el mando se queda sin batería. `Select`+`Start` sale; los guardados se rotan
   (current, prev-1, prev-2).
5. Apagar va anidado en el menú, con confirmación; ejecuta `systemctl poweroff`. La tele se
   apaga por HDMI-CEC si está disponible.

Si el menú falla y no hay mando: usa el teclado de la Pi solo para diagnóstico, o reinicia
por el botón/encendido. El menú debe reiniciarse solo (propuesta pendiente de implementación).

## 2. Preparación inicial (s7)

- Raspberry Pi OS Lite, usuario `emustream` sin privilegios, SSH por clave.
- Clonar el repo público en la Pi: `git clone https://github.com/s7lver2/emustream.git ~/emustream`;
  actualizar con `git pull --ff-only`. La guía web completa está en `docs/guia-pi/index.html`.
- Instalar dependencias: `raspi-utils` (da `vcgencmd`; no `libraspberrypi-bin`), RetroArch/PCSX-ReARMed, Moonlight (o Embedded/fkms), `evtest`, `etherwake`/`wakeonlan`, `curl`/`jq` si se usan.
- Configurar `/etc/emustream/config.toml` (host, usuario, `data_dir`, `backup_uri` del PC de
  administración, `wake_timeout_s`, audio). **No** poner contraseñas WiFi en ese archivo.
- Emparejar el panel: `emustreamctl pair generate`, aprobar con la clave pública del PC.
- Probar `status`, `games list`, `saves list` y `alerts list` con `--json`.
- Respaldar la partición de guardados y la configuración antes de cambiar nada.

## 3. Administración desde el panel (Windows)

El panel Tauri se abre en el PC dentro de casa; empareja antes de aceptar órdenes.

- **Biblioteca**: añade juego/carátula/ruta; el servicio valida extensión/ubicación y copia
  metadatos. La v1 no instala juegos desde el portátil; los de PC se gestionan en el
  portátil/Steam y el panel los registra.
- **Guardados**: lista/copia/restaura copias; el backup va al PC de administración, nunca al
  portátil. No sobrescribas lo local si el backup falla.
- **Avisos**: el panel consulta `alerts list --since` cada 30 s; muestra incidente, línea de
  tiempo y acciones (despertar, terminal SSH, marcar resuelto). El control en directo y la
  pantalla son fase 5.
- **SSH/terminal**: el panel abre Windows Terminal con `ssh` al usuario `emustream`; no se
  expone nada al exterior.
- **Actualizaciones**: `update apply` con staging y rollback; no toca guardados, biblioteca ni
  configuración de usuario. El script conserva la versión anterior.
- **Despertar**: WoL desde el panel si está habilitado; registra el resultado.

## 4. Actualizaciones y guardados

- Actualización: staging → comprobación → activar; si falla, rollback automático y salida 4/70.
  Conserva `previous`; no formatee la partición de guardados.
- Copia/rotación: 3 copias; antes de cada guardado nuevo o cambio de juego, según lo permita
  el emulador. Medir espacio antes del backup.
- PS1: memory card y cambio de disco se gestionan en el emulador; el servicio expone
  `saves list` con la tarjeta y discos detectados, no los reescribe.
- Respaldo al PC: `saves backup` con `backup_uri`; si no está configurada o falla, salida 4 y
  no se sobrescribe lo local. Nunca al portátil.

## 5. Avisos y errores

- Ante fallo, el menú muestra mensaje y botón “Avisar a s7”; el aviso incluye registros
  necesarios, se sanitiza (contraseñas, claves WiFi, tokens) y se envía al PC.
- Si el PC está apagado, el aviso se cola y se reintenta (cada 60 s mientras el menú esté
  activo; el panel también puede drenarlo al conectar).
- Si no se puede sanitizar, no se envía: se guarda local y se avisa por otra vía.
- El admin ve la notificación y puede abrir terminal SSH; no se comparte la sesión de s7 ni
  sus archivos.

## 6. Wake-on-LAN y portátil

- El portátil es de uso diario de s7: no tocar la sesión ni sus archivos. Preparar streaming
  en un espacio aislado (Wolf/contenedor) y con el usuario de Ella sin privilegios.
- Despertar desde apagado por cable (WoL en BIOS y Pop!_OS) y por WiFi. Preferible IP fija
  en el cable directo; la Raspberry prueba primero cable y luego WiFi.
- Con tapa cerrada, vigilar temperatura; el apagado automático es propuesta (10 min tras
  salir del juego, nunca si lo encendió s7). Si no despierta desde apagado, la alternativa
  es suspender y dejar enchufado, si s7 lo acepta (pendiente).
- Si el WiFi no despierta, se descarta y se queda con cable o suspensión; documentarlo.

## 7. Streaming (fases 3-5, fuera de esta entrega)

- Wolf en el portátil, separado del usuario de s7 (puede usar el socket de Docker). Moonlight
  en la Pi, integrado en el menú; ella no ve pantallas de sistema.
- Juegos `.exe` con Proton Experimental, previsiblemente vía Steam; Switch con Eden (AppImage
  Linux, falta probar dentro de Wolf). Empezar 720p60 H.264.
- NVIDIA Container Toolkit / `nvidia-drm.modeset=1` (propuesta); probar un juego tras cada
  actualización. Los guardados de estos juegos viven en el portátil.
- No se implementa streaming real en esta entrega: solo documentación y puntos de integración.

## 8. Fallos rápidos

| Síntoma | Primera acción |
| --- | --- |
| El menú no arranca | Reiniciar la consola; revisar `journalctl -u emustream-menu`; si es recurrente, restaurar la imagen/versión anterior |
| No hay mando | Pantalla de emparejado; probar otro receptor/USB; `evtest` en la Pi; recolocar el mando |
| No se enciende el portátil | Probar cable/WoL; BIOS “Power on by PCI-E/PCI”; fuente y tapa; si no, suspensión/enchufado |
| Streaming laggy | Bajar a 720p/60, bitrate 10-20 Mbps, wired; comprobar temperatura/throttling y RAM |
| Guardado en conflicto | Cerrar el emulador/proceso; no forzar; revisar `saves list` y copias |
| Aviso no llega | PC encendido y en LAN; probar SSH; revisar cola y sanitización; si no, aviso local |
| Actualización falla | No repetir a ciegas; revisar log, rollback automático y versión anterior; restaurar guardados si aplica |

## 9. Seguridad y límites

- SSH por clave, usuario sin privilegios, sudo solo por allowlist (actualización/apagado).
- Sanitizar logs antes de enviar; nunca contraseñas, claves WiFi ni tokens.
- El respaldo de guardados va al PC de administración, nunca al portátil.
- No distribuir juegos ni BIOS sin licencia; la imagen no los incluye ni los descarga.
- No abrir puertos en el router; todo en LAN. El panel no controla la consola si no está
  emparejado.