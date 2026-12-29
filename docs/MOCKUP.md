# Mockup de emustream — lectura y mapa de pantallas

Fuente: `emustream_mockup_del_menú(1).html` (tablero HTML con 13 iframes). El spec es
`spec(1).md`. El mockup es la referencia visual, no la única fuente de verdad: donde el spec
añade algo (por ejemplo «Apagar»), gana el spec.

## Pantallas del mockup

| # | Pantalla | Uso | Estado |
| --- | --- | --- | --- |
| 01 | Menú (pruébalo) | Menú principal de la consola | v1 |
| 02 | Conectar el mando | Emparejado | v1 |
| 03 | Despertando el portátil | Juego de PC en espera | v1 |
| 04 | Algo ha fallado | Error/aviso | v1 |
| 05 | Hoja para imprimir | Guía de conexión de la tele | v1 (documento) |
| 06 | Tutorial del portátil | Guía de preparación del portátil | v1 (documento) |
| 07 | Cable de red | Guía de cable directo | v1 (documento) |
| 08 | Encender el portátil | Guía de encendido | v1 (documento) |
| 09 | No encuentro el portátil | Diagnóstico de portátil ausente | v1 |
| 10 | Te están ayudando | Control remoto de s7 | fase 5 |
| 11 | Tu PC: biblioteca | Panel de administración | v1 |
| 12 | Tu PC: llega un aviso | Panel: aviso | v1 |
| 13 | Tu PC: control en directo | Panel: control | fase 5 |

Las pantallas `Nuevo · ...` (panel de estado, editar juego, instalar con comando, mando
1-3, portátil encender/usuario) no aparecen como pantallas separadas en el tablero final;
son material guiado del panel. La v1 implementa la biblioteca, el aviso y el estado de
control, no el asistente completo de alta.

## Menú principal (1280x720)

- Fondo `#23262e`, texto blanco, tipografía Figtree (títulos en Bungee/Cinzel/Bebas según
  la carátula). Barra superior `#0e1014`, 48 px: `emustream` a la izquierda; `Mando
  conectado` y `13:15` a la derecha.
- Fila de pestañas, 64 px: indicador `L1`, tres botones (`Todos`, `Clásicos`, `Del
  portátil`), indicador `R1`. La pestaña activa se pinta `#3d424e`; las demás,
  transparentes.
- Retícula: 6 columnas, 2 filas, tarjetas de 176x236 px, separación 18 px vertical / 20 px
  horizontal, centradas. Cada tarjeta es una carátula ilustrada con el título del juego.
  La seleccionada escala 1.04, tiene anillo blanco y una etiqueta blanca inferior con el
  nombre. Seleccionar otra tarjeta solo cambia el detalle; `A` lanza.
- Línea de detalle, 38 px: nombre en negrita + `sistema · ayuda`. Si es de portátil, la
  ayuda es «Se juega desde el portátil, lo despertamos por ti»; si es de consola,
  «Pulsa A para jugar».
- Barra inferior, 60 px, `#0e1014`: candado `MENÚ` a la izquierda; botones `X Mando nuevo`,
  `Y Ayuda`, `A Jugar`.
- Navegación: flechas izquierda/derecha cambian de juego; arriba/abajo saltan de fila (6
  columnas). `Q`/`E` cambian de pestaña (E siguiente, Q anterior). `A` lanza o confirma.
  `B` vuelve. `X` abre emparejado; `Y` abre ayuda/error.

Juegos (12), en orden de retícula:

1. Carrera Turbo — Super Nintendo — Raspberry
2. Isla Saltarina — Game Boy Advance — Raspberry
3. Castillo Lunar — PlayStation — Raspberry
4. Puño de Barrio — Mega Drive — Raspberry
5. Mundo Cubo — Nintendo 64 — Raspberry
6. Cueva Cristal — NES — Raspberry
7. Reino Abierto — Switch — Portátil
8. Circuito Neón — PC — Portátil
9. Granja Feliz — PC — Portátil
10. Héroes en Equipo — Switch — Portátil
11. Fondo del Mar — PC — Portátil
12. Tren Nocturno — PC — Portátil

Las seis primeras son de consola; las seis últimas se ejecutan en el portátil y el menú
las trata como «despertar». Las pestañas `Clásicos` y `Del portátil` filtran: `Todos` muestra
las 12; `Clásicos` las 6 de consola; `Del portátil` las 6 de portátil.

## Estados del menú

- **home**: retícula y detalle.
- **pair**: «Conecta tu mando», 3 pasos (enciende el mando; mantén emparejar hasta que la
  luz parpadee; espera a que la luz quede fija). `B Volver`, `A Ya está conectado`.
- **wake**: «Preparando Juego», «No tienes que hacer nada. Suele tardar menos de un minuto»,
  barra de progreso (58 %), «Paso 2 de 3: abriendo el juego», `B Cancelar`.
- **play**: «Abriendo Juego», «Para salir del juego, pulsa a la vez Select y Start», `B Volver`.
- **error**: «¿Algo no va bien?», «No has roto nada. Pulsa A y le llegará un aviso a quien
  cuida de la consola», `A Enviar aviso`. Tras enviar: «Aviso enviado. Pulsa B para volver.»
  `B Volver`.
- **sin portátil** (pantalla 09): «No encuentro el portátil», tres comprobaciones
  (¿tiene cargador? ¿está encendido? ¿la tapa está abierta?), `Y Pedir ayuda`, `A Probar
  otra vez`, `B Volver al menú`.
- **control** (pantalla 10): «Te están ayudando. Suelta el mando y mira.»,
  `B Mantén pulsado para parar`. Fase 5.

El spec añade: pausa al quedarse sin batería del mando, guardados automáticos y gestión de
partidas guardadas, apagado anidado con confirmación, y volver al menú sin teclado/ratón.
El apagado no está en el mockup; se implementa como acción de menú con diálogo de
confirmación.

## Panel de control (1280x800)

- Barra superior 40 px `#0e1014`: `emustream · panel de control`.
- Sidebar 240 px `#181a20`: `Biblioteca`, `Avisos (1)`, `Control en directo` (activo
  `#3d424e`). Al pie: `Consola conectada`, `Raspberry del salón`, `Portátil: sin respuesta`.
- Biblioteca: título `Biblioteca`, botón `Añadir juego`, zona punteada «Arrastra aquí el
  juego y su carátula», lista de 7 juegos con nombre, sistema, source (`Raspberry`/
  `Portátil`) y `Quitar`. Los juegos de ejemplo: Carrera Turbo (SNES), Isla Saltarina
  (GBA), Castillo Lunar (PS), Mundo Cubo (N64), Reino Abierto (Switch), Granja Feliz (PC)
  y uno más. La v1 usa los 12 del menú como datos de ejemplo; el panel muestra los que
  estén instalados.
- Avisos: título `Aviso nuevo`, tarjeta ámbar con `No encuentro el portátil` y metadatos
  (`Hoy, 13:15 · salón · al abrir «Reino Abierto» · pidió ayuda`), `Qué ha pasado (ejemplo)`
  con línea de tiempo monospace, y acciones: `Tomar el control`, `Despertar portátil`,
  `Abrir terminal SSH`, `Marcar resuelto`.
- Control en directo: título, `Terminar control`, marco azul con «Lo que se ve ahora en la
  tele» rejilla de carátulas y aviso de teclado (`← ↑ ↓ →`, `X Y B A`). Fase 5 en la
  implementación; la vista existe para no romper la navegación.

## Guías imprimibles

- **Hoja para imprimir**: conectar HDMI (ranura amarilla del lado largo de la caja verde;
  HDMI 1 en la tele), enchufar corriente (se enciende sola), encender la tele y elegir el
  HDMI; para apagar, usar «Apagar» en el menú y esperar un minuto antes de desenchufar.
- **Tutorial del portátil**: cargador, cable de red solo si se tiene, botón de encendido
  con la tapa abierta (no mantener apretado), dejarlo y volver a la tele; no cerrar la tapa.
- **Cable de red** y **Encender el portátil**: detalles de conexión y encendido.

## Decisiones de implementación tomadas del mockup

- 12 juegos, 3 pestañas, retícula 6x2. El mockup tiene 15 chicles pero su lógica JS usa
  12 juegos; los chicles eran decoración.
- `Clásicos` filtra consolas, no muestra todo (en el JS del mockup la pestaña intermedia
  mostraba todas; es un bug de maqueta, el nombre y el spec piden filtro).
- El apagado se añade como acción de menú, porque el spec lo exige y el mockup lo omite.
- La pantalla de control es fase 5; el panel la muestra deshabilitada/con «fase 5» hasta
  entonces.