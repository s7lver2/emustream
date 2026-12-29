# Decisiones y pendientes

## Decidido (v1, fases 0-2)

| Decisión | Motivo / detalle |
| --- | --- |
| La v1 son las fases 0 a 2: retro + administración básica, sin streaming | El spec lo delimita; Wolf/Steam/Eden son fases 3-5 y no se implementan aquí |
| Consola hasta Nintendo 64, incluida PlayStation (la primera) | Alcance explícito; N64 va justa en la 3B+ y PS1 necesita PCSX-ReARMed |
| Un solo jugador | El spec no pide multijugador en v1 |
| Menú propio en Rust (winit/softbuffer en dev; SDL2 ligero en Pi OS Lite) | Sin navegador/Electron, ligero para 1 GB; la lógica de entrada/dibujo se prueba en este equipo y el renderer se intercambia en la Pi |
| Servicio Rust `emustreamctl` como única capa que toca el sistema/emuladores | Una frontera clara; el menú y el panel piden intenciones, no rutas internas |
| CLI JSON en stdout, una línea, con `ok`; códigos de salida distintos de 0 para errores | Contrato con panel/menú y scripts; `stderr` solo diagnóstico |
| Panel Tauri 2 en Windows, frontend vanilla HTML/CSS/JS sin build step | Reutiliza el mockup y evita una toolchain pesada; backend Rust con comandos SSH |
| SSH por clave, usuario sin privilegios, sudo solo por allowlist (actualización/apagado) | Seguridad mínima y operable; sin puertos entrantes en el router |
| Emparejamiento explícito antes de aceptar órdenes; TLS/certificado fijado es propuesta | Evitar órdenes no autorizadas; v1 usa SSH |
| Guardados: 3 copias (current, prev-1, prev-2) y backup solo al PC de administración | Recuperación sin sobrescribir; nunca al portátil |
| Sanitizar logs antes de enviar (contraseñas, claves WiFi, tokens, URLs con credenciales) | Privacidad y seguridad; si no se puede sanitizar, no se envía |
| No distribuir juegos ni BIOS sin licencia; la imagen no los incluye ni los descarga | Restricción legal y del spec |
| WoL preferible por cable; WiFi como segunda vía; si WiFi falla, se descarta | Desde apagado el WiFi es frágil; la BIOS/cable es más fiable |
| Moonlight Qt primero; Embedded/fkms como fallback | El spec pide probar Qt y, si falla, Embedded/fkms |
| RetroArch 32 y 64 bits + PCSX-ReARMed para PS1 | El spec pide ambas arquitecturas; el 1 GB y el N64 justifican medir |
| Apagado anidado en el menú con confirmación | Evita apagados accidentales; el spec lo pide |
| Pausa al quedarse sin batería; `Select`+`Start` para salir | Comportamiento esperado de consola |

## Pendiente / abierto (del spec y de la entrega)

- Lista de juegos de la v1.
- Marca, modelo, procesador y gráfica del portátil; modelo de mando.
- Raspberry Pi OS de 32 o 64 bits (se decide en fase 0 con la prueba).
- Moonlight Qt vs Embedded (se decide en fase 0).
- Si WoL por cable no despierta con tapa cerrada: ¿suspender y dejar enchufado?
- Qué cuenta de Steam se usa dentro de Wolf.
- Tiempo de espera antes de apagar el portátil (propuesta: 10 min tras salir del juego).
- Quitar la pantalla de la contraseña (propuesta: Wolf como servicio no requiere login).
- Instalación remota por comando o solo por URL (fase 5; v1 limitada a biblioteca/avisos/SSH/actualizaciones).
- Pestañas del menú (Todos, Clásicos, Del portátil) frente a secciones como “Para jugar juntos”.
- Presupuesto de RAM y tiempo de arranque del menú.
- ¿Se comparte la imagen o el código? ¿Hay fecha objetivo?

## Estado del código

- `phase0/`: scripts de prueba y runner; listos para ejecutar en la Pi (con `--dry-run` en este equipo).
- `menu/`, `service/`, `panel/`: implementados y con pruebas (`make test` en 0); el panel
  usa mock persistente sin SSH. La integración real con la Pi/portátil y las fases 3-5
  (streaming/control) siguen pendientes.
- `docs/`: spec, arquitectura, protocolo, mockup, verificación, fase 0, runbook y este registro.