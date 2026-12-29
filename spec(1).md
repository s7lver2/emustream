# emustream: especificación

Actualizado el 25 de diciembre de 2026 · @s7lver

**Cómo leerlo:** lo que no lleva marca está decidido. **(Propuesta)** es una recomendación sin confirmar. Lo pendiente está reunido al final.

## 1. Idea

emustream convierte una tele en una consola que cualquiera puede usar con un mando inalámbrico, gracias a una Raspberry Pi.

- Interfaz a pantalla completa, al estilo del Big Picture de SteamOS.
- Todo en español, con explicaciones paso a paso.
- La intuitividad manda sobre el diseño.
- Emuladores y juegos retro elegidos a mano, ejecutados en la Raspberry.
- Juegos pesados ejecutados en el portátil y enviados por streaming.

## 2. Usuarios

| Quién | Qué hace |
| --- | --- |
| Ella (única usuaria de la consola) | Juega, solo con un mando y sin conocimientos técnicos |
| s7 (administrador) | Prepara el sistema, añade juegos y arregla fallos |

La consola prácticamente no sale de casa. Ella no juega mientras s7 trabaja con el portátil.

## 3. Equipos

| Equipo | Detalle |
| --- | --- |
| Consola | Raspberry Pi 3B+, 1 GB de RAM. Cargador y refrigeración sin comprar |
| Mando | Inalámbrico y barato, de Amazon. Sin comprar |
| Portátil | Pop!\_OS de 64 bits, disco sin cifrar, pensado para s7. Gráfica RTX 4060 por confirmar |
| PC de administración | Windows, dentro de casa |
| Red | WiFi; opcionalmente cable directo entre Raspberry y portátil |

**(Propuesta)** Comprar un mando con receptor USB de 2,4 GHz para evitar el emparejado Bluetooth, un cargador de 5 V y 2,5 A y un disipador.

## 4. Alcance

**La v1 son las fases 0 a 2:** retro y administración básica, sin streaming.

- Consolas hasta Nintendo 64, **incluida PlayStation** (la primera).
- Un solo jugador.
- Juegos escogidos uno a uno y probados en la placa.

## 5. Consola

### 5.1 Encendido, apagado y menú

- Se llega al menú sin teclado ni ratón.
- Se enciende al enchufarla (para volver a encender tras apagar, se desenchufa y se enchufa).
- «Apagar» va anidado dentro del menú. Falta añadirlo al mockup.
- Audio por HDMI, con control de volumen y HDMI-CEC.
- Si el menú falla, ella puede reiniciar la consola. **(Propuesta)** Que el menú se reinicie solo con systemd, para que no tenga que hacer nada.

### 5.2 Mando

- La pantalla de emparejado se abre sola si no hay mando.
- El sistema detecta la distribución de botones; si no puede, la pregunta con un cuestionario.
- Si el mando se queda sin batería, el juego se pausa.
- **(Propuesta)** Usar la base de mandos de SDL2 y, si el mando es desconocido, pedir «pulsa el botón de abajo» en vez de nombres. Abajo acepta y derecha vuelve, sea cual sea la letra.

### 5.3 Partidas

- Guardado automático.
- Sistema de gestión de partidas guardadas.
- PlayStation: guardado en memory card y cambio de disco sencillo en juegos de varios discos.
- **(Propuesta)** Partidas en una partición aparte, con las tres últimas copias y respaldo en el PC de administración. Nada de ese respaldo va al portátil.

### 5.4 Configuración y actualizaciones

- WiFi y ajustes en un archivo de configuración, que s7 edita por SSH. No hay pantalla para ello en el panel.
- Actualización con un script que s7 ejecuta por SSH.
- **(Propuesta)** Dejar el archivo en la partición de arranque: si cambia la contraseña del WiFi, SSH no llegará y habrá que editarlo metiendo la SD en el PC.
- **(Propuesta)** El script conserva la versión anterior para poder volver atrás.

### 5.5 Errores

- Ante un fallo, ella ve un mensaje con un botón para avisar a s7.
- Al administrador le salta una notificación.
- El aviso incluye todos los registros del sistema necesarios para diagnosticar.
- Si el PC está apagado, el aviso se guarda y se reintenta.
- **(Propuesta)** Quitar contraseñas y claves de WiFi de los registros antes de enviarlos.

## 6. Panel de administración (Windows)

App en Tauri en el PC y un servicio en Rust en la Raspberry.

| Función | Fase |
| --- | --- |
| Añadir y quitar juegos; carátulas, títulos y demás datos | 2 |
| Gestión de partidas guardadas | 2 |
| Recepción de errores | 2 |
| Acceso por SSH | 2 |
| Temperatura, memoria, juego en curso y alimentación | 5 |
| Progreso de descargas enviadas en remoto | 5 |
| Instalación remota de juegos | 5 |
| Tomar el control | 5 |
| Ver la pantalla en directo (si resulta viable) | 5 |

- Funciona solo dentro de casa, sin abrir puertos en el router.
- Exige emparejar el PC antes de aceptar órdenes.
- El cifrado no es obligatorio; se añade si cuesta poco. **(Propuesta)** TLS con el certificado fijado al emparejar.
- Ella recibe un aviso en pantalla solo cuando s7 toma el control, no cuando mira. **(Propuesta)** Contarle una vez que su pantalla se puede ver.
- Instalación remota: la idea inicial es adjuntar un comando que se ejecute hasta terminar la descarga, en un espacio aislado y sin permisos de administrador. **(Propuesta)** Limitar el panel a pegar una URL y dejar los comandos para SSH.

## 7. Streaming desde el portátil (después de la v1)

### 7.1 Software

- Wolf en el portátil, separado del usuario de s7. Se acepta que use el socket de Docker.
- Moonlight en la Raspberry, integrado en el menú: ella nunca ve sus pantallas.
- Juegos `.exe` con Proton Experimental, previsiblemente a través de Steam.
- Switch con Eden (hay AppImage para Linux; falta probarlo dentro de Wolf).
- **(Propuesta)** NVIDIA Container Toolkit para evitar regenerar a mano el volumen del driver, con `nvidia-drm.modeset=1`. Probar un juego tras cada actualización.
- **(Propuesta)** Empezar en 720p a 60 fps con H.264.

Las partidas de estos juegos se guardan en el portátil, porque se ejecutan allí.

### 7.2 Encendido y apagado

- Despertar el portátil **desde apagado**, por WiFi y por cable.
- Preferiblemente con la tapa cerrada.
- El portátil vuelve a dormirse cuando la consola deja de necesitarlo.
- Si no está disponible, sus juegos salen en gris.

**Riesgo:** desde apagado, el WiFi casi seguro no funcionará y el cable depende de la BIOS.

- **(Propuesta)** IP fija en el cable directo; la Raspberry prueba primero el cable y luego el WiFi.
- **(Propuesta)** Apagar 10 minutos después de salir del juego, y nunca si lo encendió s7.

### 7.3 Usuario en el portátil

- Ella tiene un usuario sin privilegios, que solo usa ella.
- El mockup incluye una pantalla que muestra su contraseña en la tele. **(Propuesta)** Quitarla: con Wolf como servicio no debería hacer falta iniciar sesión.

## 8. Plan por fases

| Fase | Qué entra | Se da por buena cuando |
| --- | --- | --- |
| 0. Pruebas | Verificar lo dudoso antes de programar | Se sabe qué es viable |
| 1. Jugar sin ayuda (v1) | Menú, emparejado, botones, pausa, partidas, apagar | Ella juega y apaga sin preguntar |
| 2. Administrar (v1) | Biblioteca, partidas, errores, SSH, actualizaciones | Se añade un juego y se recupera una partida desde el PC |
| 3. Streaming a mano | Wolf, Steam, Eden y juegos en gris | Un juego de cada tipo va fluido |
| 4. Streaming sin ayuda | Encendido remoto, tapa cerrada, apagado automático | Ella juega sin que s7 toque el portátil |
| 5. Extras | Estado, descargas, instalación remota, control y pantalla | No empeora el juego |

### Fase 0 en detalle

En Raspberry Pi OS Lite, sin programar.

| Prueba | Cómo | Pasa si |
| --- | --- | --- |
| N64 y PS1 | RetroArch en 32 y 64 bits; PCSX-ReARMed para PS1 | 15 minutos a velocidad normal, sin cortes de audio |
| Temperatura y corriente | `vcgencmd measure_temp` y `vcgencmd get_throttled` | Menos de 60 °C y `0x0` |
| Moonlight | Moonlight Qt contra Sunshine (solo para la prueba), 720p60 H.264; si falla, Moonlight Embedded con `fkms` | Jugable, con RAM suficiente y vuelta limpia |
| Encendido por cable | Wake-on-LAN en BIOS y Pop!\_OS; `sudo etherwake -i eth0 <MAC>` | 5 de 5 desde apagado, con la tapa cerrada |
| Encendido por WiFi | La misma prueba sin cable | Si falla, se descarta |
| Mando | `evtest` | Responden todos los botones y reconecta |

## 9. Restricciones y avisos

- 1 GB de RAM: sistema y menú muy ligeros. El menú propio sería en Rust con SDL2 sobre Raspberry Pi OS Lite; hay que comprobar cuánto del diseño del mockup cabe.
- Nintendo 64 va justa en la 3B+.
- Ver la pantalla en directo consume recursos: solo bajo demanda.
- El portátil es de uso diario: la preparación para streaming no debe tocar la sesión ni los archivos de s7.
- Con la tapa cerrada hay que vigilar la temperatura del portátil.
- La imagen del sistema no debe distribuir juegos ni BIOS sin licencia.

## 10. Pendiente

- [ ] Lista de juegos de la v1.
- [ ] Marca, modelo, procesador y gráfica del portátil.
- [ ] Modelo de mando.
- [ ] Raspberry Pi OS de 32 o 64 bits (se decide en la fase 0).
- [ ] Moonlight Qt o Embedded (fase 0).
- [ ] Si no despierta desde apagado: ¿vale dejarlo suspendido y enchufado?
- [ ] Qué cuenta de Steam se usa dentro de Wolf.
- [ ] Tiempo de espera antes de apagar el portátil.
- [ ] ¿Se quita la pantalla de la contraseña?
- [ ] ¿Instalación remota por comando o solo por URL?
- [ ] Pestañas del menú (Todos, Clásicos, Del portátil) frente a secciones como «Para jugar juntos».
- [ ] Presupuesto de RAM y tiempo de arranque del menú.
- [ ] ¿Se va a compartir la imagen o el código?
- [ ] ¿Hay fecha objetivo?
