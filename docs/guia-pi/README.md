# Guía web de preparación de la Raspberry Pi

Web estática y autocontenida (HTML + CSS + JS, sin dependencias externas ni servidor) que
recorre la puesta en marcha de la Raspberry Pi 3B+ desde cero hasta validar el menú. El repo
público es <https://github.com/s7lver2/emustream> y la Pi lo clona en `~/emustream`.

1. Material y datos.
2. Flashear la microSD con Raspberry Pi Imager.
3. Primer arranque y SSH (por qué falla `.local` en Windows y cómo encontrar la IP).
4. Arreglo del error de `apt` (`libdtovl0 : Breaks: libraspberrypi0`): usar `raspi-utils` en
   lugar de `libraspberrypi-bin`.
5. Dependencias base y permisos (`input`, `video`).
6. Clonar el repo en la Pi (`~/emustream`) y ejecutar el plan en seco.
7. Potencia, temperatura y mando.
8. Emuladores (RetroPie-Setup, ROM/BIOS, 15 min por configuración).
9. Moonlight contra Sunshine (Qt y fallback Embedded/fkms).
10. Wake-on-LAN por cable y por WiFi.
11. Recoger resultados en `work/` y cerrar la fase 0.
12. Validar el menú con SDL2/KMSDRM en la Pi.

## Cómo abrirla

Haz doble clic en `index.html` (se abre con el navegador) o:

```powershell
Start-Process E:\emustream\docs\guia-pi\index.html
```

No necesita internet. El tema claro/oscuro, los pasos marcados y los datos de red que
escribas en «Ajusta la guía a tu red» se guardan solo en `localStorage` del navegador; no
salen de tu equipo. El botón «Restablecer» vuelve a los valores de ejemplo.

## Qué es dinámico

- `app.js` sustituye en los bloques de comandos las IP de ejemplo (`192.168.0.34` de la Pi,
  `192.168.0.50` del portátil) y la MAC de ejemplo (`AA:BB:CC:DD:EE:FF`) por las que escribas.
- Botones de copiar por bloque de terminal, con alternativa para `file://`.
- Progreso de pasos (12) y scroll-spy del índice.

## Cuándo actualizarla

Si cambian los scripts de `phase0/` o el procedimiento de `docs/PHASE0.md` /
`docs/RUNBOOK.md`, actualiza la sección correspondiente de `index.html` y la fecha del pie.
Los resultados reales de hardware siguen viviendo en `E:\emustream\work\` (ignorado por git).
