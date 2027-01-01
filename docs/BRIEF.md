# emustream — breve de coordinación (para subagentes)

Proyecto: convertir una tele en una consola retro que usa una Raspberry Pi 3B+ y un portátil
Pop!_OS para juegos pesados por streaming. Usuaria: Ella, que juega con un mando y sin
conocimientos técnicos. Administrador: s7, que prepara el sistema, añade juegos y arregla fallos.

## Alcance de esta entrega

- **v1 = fases 1 y 2 del spec**: menú de la consola, emparejado de mando, botones, pausa,
  partidas guardadas, apagado y panel de administración básico (biblioteca, avisos, SSH,
  actualizaciones). **El streaming (fase 3 en adelante) queda fuera del código**: se documenta
  y se dejan puntos de integración, pero no se implementa Moonlight/Wolf/Steam/Eden.
- **Fase 0** es un kit de pruebas para hardware real (scripts + checklist), no se puede ejecutar
  aquí porque no hay Raspberry Pi ni portátil conectados.
- No se distribuyen juegos ni BIOS con licencia. La librería de ejemplo es ficticia y sirve
  para el diseño.

## Restricciones del spec que no se pueden ignorar

- Raspberry Pi 3B+, 1 GB de RAM: el menú debe ser ligero, sin navegador ni Electron.
- Sin comprar hardware: el mando es de 2,4 GHz/USB, el cargador 5 V/2,5 A y un disipador.
  No inventar modelos ni precios.
- Todo en español. Las explicaciones al usuario son paso a paso y no tecnicistas.
- Un solo jugador. Consolas hasta PS1 (la primera) y N64; los juegos de PC se ejecutan en el
  portátil y se despierta solo.
- Guardados automáticos; gestión de partidas guardadas; PS1 con memory card y cambio de disco.
- Error: la usuaria ve un mensaje y un botón para avisar a s7; al administrador le llega una
  notificación con logs; si el PC está apagado, el aviso se guarda y se reintenta; hay que
  quitar contraseñas y claves WiFi de los registros antes de enviarlos.
- El panel es Tauri en el PC Windows y un servicio en Rust en la Pi. Funciona en casa, sin
  puertos abiertos en el router; exige emparejar el PC antes de aceptar órdenes.
- El portátil es de uso diario: nada de la preparación para streaming debe tocar la sesión ni
  los archivos de s7. Con tapa cerrada, vigilar temperatura.
- La imagen no debe incluir juegos/BIOS sin licencia.

## Arquitectura propuesta (contrato)

```
menu/                  Rust: menú de la consola (winit + softbuffer para escritorio; backend
                       SDL2 opcional con --features sdl2 para la Pi, ver docs/SDL2_BACKEND.md)
panel/                 Tauri 2 (Windows) + HTML/CSS/JS vanilla + Rust en src-tauri
service/               Rust: servicio/CLI de la Pi (emustreamctl), cola de avisos, guardados,
                       actualizaciones, energía
proto/                 datos compartidos y contrato (games.json, protocol.md)
phase0/                scripts y checklist de verificación de hardware
scripts/               reservado para utilidades de instalación/actualización (v1: emustreamctl)
docs/                  arquitectura, protocolo, mockup, fase 0, runbook, decisiones
tests/                 pruebas de integración/protocolo
```

- El menú habla con el servicio por localhost (CLI/socket). El panel habla con la Pi por SSH
  usando `emustreamctl`; el panel no necesita puerto entrante en la Pi.
- `emustreamctl` es la frontera estable entre menú, panel y servicio. Usa JSON en stdout y
  códigos de salida distintos para errores esperados/no esperados.
- Emparejamiento: clave SSH ed25519 del PC en la Pi (~/.ssh/authorized_keys para el usuario
  `emustream`) y token local en el panel. TLS se documenta como opción; v1 usa SSH.
- Guardados: tres copias rotativas en una partición/carpeta aparte; respaldo al PC de
  administración, nunca al portátil. El portátil guarda lo suyo porque ejecuta ahí.
- Avisos: la Pi intenta enviar al PC; si falla, guarda en cola y reintenta. Los logs se
  sanitizan (contraseñas, claves WiFi, tokens) antes de enviar.
- Actualizaciones: script que guarda la versión anterior, aplica la nueva, prueba y hace
  rollback si falla. No toca la sesión de s7 ni los archivos del portátil.
- Apagar: anidado en el menú, con confirmación; el mockup original no lo incluye, el spec sí.

## Mockup (referencia visual)

El mockup es un tablero HTML con 13 pantallas. Las relevantes para v1 son:

- **Menú** (1280x720): barra superior `emustream` / `Mando conectado` / hora; pestañas
  `Todos`, `Clásicos`, `Del portátil`; retícula 6x2 de 176x236 px con carátulas ilustradas;
  línea de detalle `Juego · sistema · ayuda`; barra inferior `MENÚ`, `X Mando nuevo`,
  `Y Ayuda`, `A Jugar`.
- **Conecta tu mando**: 3 pasos; `B Volver`, `A Ya está conectado`.
- **Preparando Juego**: barra de progreso, `Paso 2 de 3: abriendo el juego`, `B Cancelar`.
- **Abriendo Juego**: instrucción de salir con `Select` + `Start`, `B Volver`.
- **¿Algo no va bien?**: `A Enviar aviso`; estado `Aviso enviado`; `B Volver`.
- **No encuentro el portátil**: tres comprobaciones, `Y Pedir ayuda`, `A Probar otra vez`,
  `B Volver al menú`.
- **Te están ayudando**: mensaje de control, `B Mantén pulsado para parar`.
- **Panel de control** (1280x800): sidebar `Biblioteca`, `Avisos (1)`, `Control en directo`;
  biblioteca con 7 juegos, sistema y source (`Raspberry`/`Portátil`), botón `Quitar`;
  aviso con tarjeta, línea de tiempo y acciones (`Tomar el control`, `Despertar portátil`,
  `Abrir terminal SSH`, `Marcar resuelto`); control con pantalla placeholder.
- Las pantallas `Nuevo · ...` son tutoriales/guiado del panel; no son la v1 completa.

Los 12 juegos del mockup (id, nombre, sistema, source):
1 Carrera Turbo — Super Nintendo — Raspberry
2 Isla Saltarina — Game Boy Advance — Raspberry
3 Castillo Lunar — PlayStation — Raspberry
4 Puño de Barrio — Mega Drive — Raspberry
5 Mundo Cubo — Nintendo 64 — Raspberry
6 Cueva Cristal — NES — Raspberry
7 Reino Abierto — Switch — Portátil
8 Circuito Neón — PC — Portátil
9 Granja Feliz — PC — Portátil
10 Héroes en Equipo — Switch — Portátil
11 Fondo del Mar — PC — Portátil
12 Tren Nocturno — PC — Portátil

Ojo: el mockup muestra 15 chicles de texto pero su lógica JS usa 12 juegos y 3 pestañas.
Implementa 12 juegos y 3 pestañas; los chicles eran decoración/versión anterior.

## Reglas para los subagentes

- Cada uno dueño de sus carpetas. No modificar carpetas ajenas; si necesitas algo compartido,
  escríbelo en `docs/` o `proto/` y avísalo en el resumen.
- Código compilable y probado, no stubs declarados como terminados. Si algo no se puede
  compilar en este entorno, dilo y deja la build documentada con el comando exacto.
- Texto de usuario en español. Nada de contraseñas, claves ni tokens reales en el repo.
- No descargues ni redistribuyas juegos/BIOS. Los datos de ejemplo son ficticios.
- Documenta supuestos y pendientes del spec (lista de juegos, modelo de mando, portátil,
  32/64 bits, Moonlight Qt/Embedded, etc.).
- Usa `cargo build`, `cargo test` y los comandos de build que correspondan. Ejecuta pruebas
  reales y pega el resultado en tu resumen.