#!/usr/bin/env bash
# check_controller.sh - prueba el mando con evtest: botones, ejes y reconexion.
#
# Criterio de fase 0 (spec 8, "Mando"): responden todos los botones y reconecta.
# La prueba es fisica: un humano debe pulsar cada boton mientras el script espera.
# No requiere juegos ni BIOS. El menu/SDL leera el mismo dispositivo evdev que
# aqui, pero la deteccion de nombres de botones en el menu es una prueba aparte.
#
# En --dry-run no pide pulsaciones, solo lista dispositivos y registra DRYRUN.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

DEVICE=""
TIMEOUT=20
RECONNECT_TIMEOUT=90
NO_RECONNECT=0
LIST_ONLY=0

usage() {
  cat <<EOF
check_controller.sh - prueba el mando con evtest (botones, ejes y reconexion).

Uso:
  bash check_controller.sh [opciones]

Opciones:
  --device RUTA|OSTRAS     Event device (ej. /dev/input/event2) o parte del nombre.
                          Si se omite y hay uno solo, lo usa; con varios pide elegir.
  --timeout SEGUNDOS       Tiempo por boton (por defecto: 20).
  --reconnect-timeout S    Tiempo para que el mando reaparezca (por defecto: 90).
  --no-reconnect           Omite la prueba de reconexion (queda WARN, no PASS).
  --list                   Solo lista dispositivos de entrada y sale.
  --dry-run                No pide pulsaciones; registra DRYRUN y sale 0.
  --yes, -y                No pregunta confirmaciones (la reconexion sigue siendo
                          fisica: el script te avisara para desconectar).
  --help, -h               Esta ayuda.

Ejemplos:
  bash check_controller.sh
  bash check_controller.sh --device /dev/input/event2 --timeout 15
  bash check_controller.sh --list
  bash check_controller.sh --dry-run

Botones comprobados (kernel evdev): A/B/X/Y, C/Z, L1/R1 (TL/TR), L2/R2 (TL2/TR2),
Select, Start, Mode, L3/R3 (THUMBL/THUMBR), d-pad y ejes de los dos stick.
Los nombres del kernel no siempre coinciden con la etiqueta del mando; el script
muestra el codigo evdev para que s7 lo vincule con el manual.
EOF
}

while (( $# > 0 )); do
  case "$1" in
    --device) [[ $# -ge 2 ]] || { printf 'Falta el valor de --device\n' >&2; exit 2; }; DEVICE="$2"; shift 2 ;;
    --timeout) [[ $# -ge 2 ]] || { printf 'Falta el valor de --timeout\n' >&2; exit 2; }; TIMEOUT="$2"; shift 2 ;;
    --reconnect-timeout) [[ $# -ge 2 ]] || { printf 'Falta el valor de --reconnect-timeout\n' >&2; exit 2; }; RECONNECT_TIMEOUT="$2"; shift 2 ;;
    --no-reconnect) NO_RECONNECT=1; shift ;;
    --list) LIST_ONLY=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) printf 'Opcion no reconocida: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

[[ "$TIMEOUT" =~ ^[0-9]+$ ]] && (( TIMEOUT > 0 )) || { printf '--timeout debe ser un entero positivo\n' >&2; exit 2; }
[[ "$RECONNECT_TIMEOUT" =~ ^[0-9]+$ ]] && (( RECONNECT_TIMEOUT > 0 )) || { printf '--reconnect-timeout debe ser un entero positivo\n' >&2; exit 2; }

init_runtime "check_controller"
log INFO "device=${DEVICE:-auto} timeout=${TIMEOUT}s reconnect_timeout=${RECONNECT_TIMEOUT}s no_reconnect=$NO_RECONNECT dry_run=$DRY_RUN"

# ---------------------------------------------------------------------------
# Utilidades evdev
# ---------------------------------------------------------------------------

sys_attr() {
  local dev="$1" attr="$2" base
  base="/sys/class/input/${dev##*/}"
  # Las capacidades (ev/abs/key) viven en device/capabilities/; el resto
  # (name, uevent...) en el propio nodo o en device/.
  for f in "$base/device/capabilities/$attr" "$base/$attr" "$base/device/$attr"; do
    if [[ -r "$f" ]]; then
      cat "$f" 2>/dev/null || true
      return 0
    fi
  done
}

input_dev_name() {
  local ev="${1##*/}"   # event3
  [[ "$ev" == event* ]] || ev="event$ev"
  awk -v target="$ev" '
    /^N: Name=/ {name=substr($0, index($0,"=")+1)}
    /^H: Handlers=/ {
      h=substr($0, index($0,"=")+1)
      n=split(h, a, " ")
      for (i=1;i<=n;i++) if (a[i]==target) {gsub(/^"|"$/, "", name); print name; exit}
    }
  ' /proc/bus/input/devices 2>/dev/null || true
}

# has_bit BITS BIT -> 0 si el bit esta puesto. Acepta el formato de
# /sys/class/input/*/device/capabilities/*: palabras hex de 64 bits separadas
# por espacios, de la mas significativa (izquierda) a la menos (derecha).
# La aritmetica de bash no cubre enteros de 300+ bits, por eso se indexa el
# digito hexadecimal que contiene el bit.
has_bit() {
  local bits="${1:-}" bit="${2:-0}" w i n word digit_idx digit dval shift
  local -a words
  [[ -n "$bits" ]] || return 1
  bits="${bits//0x/}"
  read -r -a words <<<"$bits"
  n=${#words[@]}
  (( n > 0 )) || return 1
  w=$(( bit / 64 ))
  i=$(( n - 1 - w ))          # palabras de derecha a izquierda
  (( i >= 0 && i < n )) || return 1
  word="${words[$i],,}"
  while (( ${#word} < 16 )); do word="0$word"; done
  (( ${#word} > 16 )) && word="${word: -16}"
  digit_idx=$(( 16 - 1 - (bit % 64) / 4 ))
  digit="${word:digit_idx:1}"
  case "$digit" in
    [0-9]) dval=$((10#$digit)) ;;
    [a-f]) dval=$((16#${digit})) ;;
    *) return 1 ;;
  esac
  shift=$(( bit % 4 ))
  if (( (dval >> shift) & 1 )); then
    return 0
  fi
  return 1
}

has_key() {
  local bits
  bits="$(sys_attr "$1" key)"
  [[ -n "$bits" ]] && has_bit "$bits" "$2"
}

has_abs() {
  local bits
  bits="$(sys_attr "$1" abs)"
  [[ -n "$bits" ]] && has_bit "$bits" "$2"
}

is_gamepad_like() {
  local dev="$1" ev abs
  ev="$(sys_attr "$dev" ev)"
  abs="$(sys_attr "$dev" abs)"
  [[ -n "$ev" && -n "$abs" ]] || return 1
  has_bit "$ev" 1 || return 1   # EV_KEY
  has_bit "$ev" 3 || return 1   # EV_ABS
  return 0
}

discover_gamepads() {
  local dev
  for dev in /dev/input/event*; do
    [[ -e "$dev" ]] || continue
    is_gamepad_like "$dev" || continue
    printf '%s\t%s\n' "$dev" "$(input_dev_name "$dev")"
  done | sort -u
}

resolve_device() {
  local dev name
  if [[ -z "$DEVICE" ]]; then
    return 0
  fi
  if [[ -e "$DEVICE" && -c "$DEVICE" ]]; then
    printf '%s' "$DEVICE"
    return 0
  fi
  # Puede ser una parte del nombre o el numero de event.
  while IFS=$'\t' read -r dev name; do
    if [[ "$dev" == *"$DEVICE"* || "$name" == *"$DEVICE"* ]]; then
      printf '%s' "$dev"
      return 0
    fi
  done < <(discover_gamepads)
  return 1
}

# ---------------------------------------------------------------------------
# Tabla de botones y ejes: etiqueta | nombre evdev | codigo | key|abs
# ---------------------------------------------------------------------------
ROWS=(
  "A (aceptar)|BTN_SOUTH|304|key"
  "B (volver)|BTN_EAST|305|key"
  "X|BTN_NORTH|307|key"
  "Y|BTN_WEST|308|key"
  "C/Z|BTN_C|306|key"
  "L1/LB|BTN_TL|310|key"
  "R1/RB|BTN_TR|311|key"
  "L2/LT|BTN_TL2|312|key"
  "R2/RT|BTN_TR2|313|key"
  "Select/Back|BTN_SELECT|314|key"
  "Start|BTN_START|315|key"
  "Mode/System|BTN_MODE|316|key"
  "L3|BTN_THUMBL|317|key"
  "R3|BTN_THUMBR|318|key"
  "D-pad arriba|BTN_DPAD_UP|544|key"
  "D-pad abajo|BTN_DPAD_DOWN|545|key"
  "D-pad izquierda|BTN_DPAD_LEFT|546|key"
  "D-pad derecha|BTN_DPAD_RIGHT|547|key"
  "Trigger izquierdo (ABS_Z)|ABS_Z|2|abs"
  "Trigger derecho (ABS_RZ)|ABS_RZ|5|abs"
  "D-pad izquierda/derecha|ABS_HAT0X|16|abs"
  "D-pad arriba/abajo|ABS_HAT0Y|17|abs"
  "Stick izq. izquierda/derecha|ABS_X|0|abs"
  "Stick izq. arriba/abajo|ABS_Y|1|abs"
  "Stick dcho. izquierda/derecha|ABS_RX|3|abs"
  "Stick dcho. arriba/abajo|ABS_RY|4|abs"
)

wait_for_event() {
  local dev="$1" code="$2" kind="$3" timeout="$4" log="$5" cap deadline found=0 line
  : >"$log"
  # stdbuf -oL: fuerza salida linea a linea aunque stdout sea un fichero; si no,
  # algunos evtest/sistemas pueden retener los eventos en el buffer de stdio y
  # parecer que el mando "no responde" hasta llenarlo o cerrar el proceso.
  if have stdbuf; then
    stdbuf -oL -eL evtest "$dev" >"$log" 2>&1 &
  else
    evtest "$dev" >"$log" 2>&1 &
  fi
  cap=$!
  sleep 1
  deadline=$(( $(date +%s) + timeout ))
  while (( $(date +%s) < deadline )); do
    if [[ "$kind" == "key" ]]; then
      if grep -qE "type 1 \(EV_KEY\), code ${code} \([^)]*\), value [12]" "$log" 2>/dev/null; then
        found=1
        break
      fi
    else
      if grep -qE "type 3 \(EV_ABS\), code ${code} \([^)]*\), value (-?[1-9][0-9]*)" "$log" 2>/dev/null; then
        found=1
        break
      fi
    fi
    sleep 0.2
  done
  kill "$cap" 2>/dev/null || true
  wait "$cap" 2>/dev/null || true
  if (( found == 0 )); then
    if grep -qiE 'permission denied|no such device|not found' "$log" 2>/dev/null; then
      printf 'ERROR-EVTEST' >&2
      return 2
    fi
    return 1
  fi
  # Linea real del evento (las lineas del listado de capacidades no llevan
  # "Event: time" y antes se colaban en el detalle).
  line="$(grep -m1 -E '^Event: time.*type [0-9]+ \((EV_KEY|EV_ABS)\), code '"${code}"' \(' "$log" 2>/dev/null | sed 's/^Event: time [0-9.]*, //; s/^ *//' || true)"
  LAST_EVENT_LINE="${line:-evento code ${code}}"
  return 0
}

LAST_EVENT_LINE=""

probe_button() {
  local dev="$1" id="$2" label="$3" code="$4" kind="$5" log="$RESULTS_DIR/evtest-last.log"
  local rc=0
  printf '\n>>> Pulsa "%s" (evdev %s / %s) ahora. No aprietes otros botones. Ventana: %ss\n' \
    "$label" "$code" "$kind" "$TIMEOUT"
  if wait_for_event "$dev" "$code" "$kind" "$TIMEOUT" "$log"; then
    rc=0
  else
    rc=$?
  fi
  if (( rc == 0 )); then
    _pass "$id" "$label: ${LAST_EVENT_LINE:-evento detectado}"
  elif (( rc == 2 )); then
    _fail "$id" "$label: evtest no pudo leer $dev (permisos o dispositivo); revisa el grupo input y que el mando siga conectado"
  else
    local seen
    seen="$(grep '^Event: time' "$log" 2>/dev/null | sed 's/^Event: time [0-9.]*, //' | grep -oE 'type [0-9]+ \([^)]*\), code [0-9]+ \([^)]*\), value -?[0-9]+' | sort -u | head -n 6 | tr '\n' '; ' | sed 's/; $//')"
    if [[ -n "$seen" ]]; then
      _fail "$id" "$label: no se detecto la pulsacion en ${TIMEOUT}s; llegaron otros eventos: ${seen}"
    else
      _fail "$id" "$label: no se detecto la pulsacion en ${TIMEOUT}s y no llego ningun evento del mando; comprueba el cable/receptor y que pulsaste lo que pide el enunciado"
    fi
  fi
  return "$rc"
}

# ---------------------------------------------------------------------------
# Descubrimiento y seleccion
# ---------------------------------------------------------------------------
if (( LIST_ONLY == 1 )); then
  section "check_controller: dispositivos de entrada"
  found_any=0
  while IFS=$'\t' read -r dev name; do
    found_any=1
    printf '  %-22s %s\n' "$dev" "$name"
  done < <(discover_gamepads)
  if (( found_any == 0 )); then
    _warn "dispositivos" "no se encontro ningun dispositivo con ejes y botones (evdev). Conecta el mando y vuelve a intentar"
  else
    _pass "dispositivos" "dispositivos con ejes/botones encontrados (usa --device para fijar uno)"
  fi
  log INFO "todos los dispositivos:"
  for dev in /dev/input/event*; do
    [[ -e "$dev" ]] || continue
    printf '  %-22s %s\n' "$dev" "$(input_dev_name "$dev")"
  done
  finish
fi

if (( DRY_RUN == 1 )); then
  section "check_controller: dry-run"
  if ! have evtest; then
    _dryrun "dependencia:evtest" "falta evtest; en ejecucion real instala 'sudo apt install evtest'"
    finish
  fi
  _pass "dependencia:evtest" "$(command -v evtest)"
  log INFO "dispositivos candidatos:"
  discover_gamepads | while IFS=$'\t' read -r dev name; do log INFO "  $dev  $name"; done
  _dryrun "botones" "pediria pulsar las ${#ROWS[@]} entradas de la tabla con ventana de ${TIMEOUT}s cada una"
  _dryrun "reconexion" "avisaria para desconectar el receptor y comprobara que el mando reaparece (max ${RECONNECT_TIMEOUT}s)"
  finish
fi

# ---------------------------------------------------------------------------
# Comprobaciones reales
# ---------------------------------------------------------------------------
if ! have evtest; then
  _fail "dependencia:evtest" "falta evtest; instala 'sudo apt install evtest'"
  finish
fi
_pass "dependencia:evtest" "$(command -v evtest)"

if [[ "$(id -un)" != "root" ]] && ! id -nG | tr ' ' '\n' | grep -qx input; then
  _fail "permisos:input" "tu usuario no esta en el grupo input; ejecuta 'sudo usermod -aG input \$USER' y vuelve a iniciar sesion (o usa sudo)"
  finish
fi

CHOSEN="$(resolve_device || true)"
if [[ -z "$CHOSEN" ]]; then
  mapfile -t CANDIDATES < <(discover_gamepads)
  if (( ${#CANDIDATES[@]} == 0 )); then
    _fail "dispositivo" "no se encontro ningun mando en evdev. Abre la pantalla de emparejamiento del menu (se abre sola sin mando) y sigue el procedimiento del mando/receptor; luego vuelve a ejecutar este script"
    finish
  fi
  if [[ ! -t 0 ]]; then
    _fail "dispositivo" "hay varios mandos y no se puede preguntar sin terminal: usa --device /dev/input/eventN"
    finish
  fi
  log INFO "mandos detectados:"
  i=0
  for entry in "${CANDIDATES[@]}"; do
    i=$((i + 1))
    printf '  %d) %s  %s\n' "$i" "${entry%%$'\t'*}" "${entry#*$'\t'}"
  done
  printf 'Elige el mando (numero): '
  read -r choice || true
  if [[ "$choice" =~ ^[0-9]+$ ]] && (( choice >= 1 && choice <= ${#CANDIDATES[@]} )); then
    CHOSEN="${CANDIDATES[$((choice - 1))]}"
    CHOSEN="${CHOSEN%%$'\t'*}"
  else
    _fail "dispositivo" "eleccion no valida: '${choice:-vacío}'"
    finish
  fi
fi

if [[ ! -e "$CHOSEN" ]]; then
  _fail "dispositivo" "no existe o no es un dispositivo de entrada: $CHOSEN"
  finish
fi

DEV_NAME="$(input_dev_name "$CHOSEN")"
if ! is_gamepad_like "$CHOSEN"; then
  _fail "dispositivo" "$CHOSEN ($DEV_NAME) no parece un mando: no expone EV_KEY+EV_ABS. Usa --device con otro dispositivo"
  finish
fi
_pass "dispositivo" "$CHOSEN ($DEV_NAME)"

# ---------------------------------------------------------------------------
# Barrido de botones y ejes
# ---------------------------------------------------------------------------
section "check_controller: barrido"
log INFO "mando: $CHOSEN ($DEV_NAME). Lee la consola y pulsa los botones cuando lo pida."
PASS_BTN=0
FAIL_BTN=0
SKIP_BTN=0

for row in "${ROWS[@]}"; do
  IFS='|' read -r label name code kind <<<"$row"
  local_slug="$(printf '%s' "$label" | tr '[:upper:]' '[:lower:]' | tr -cs 'a-z0-9' '_' | sed 's/^_*//; s/_*$//')"
  if [[ "$kind" == "key" ]]; then
    local_id="boton:${local_slug}"
  else
    local_id="eje:${local_slug}"
  fi
  if [[ "$kind" == "key" ]]; then
    if ! has_key "$CHOSEN" "$code"; then
      _skip "$local_id" "$label: el dispositivo no expone $name (code $code); puede ser normal en este mando"
      SKIP_BTN=$((SKIP_BTN + 1))
      continue
    fi
  else
    if ! has_abs "$CHOSEN" "$code"; then
      _skip "$local_id" "$label: el dispositivo no expone $name (code $code); puede ser normal en este mando"
      SKIP_BTN=$((SKIP_BTN + 1))
      continue
    fi
  fi
  if probe_button "$CHOSEN" "$local_id" "$label" "$code" "$kind"; then
    PASS_BTN=$((PASS_BTN + 1))
  else
    FAIL_BTN=$((FAIL_BTN + 1))
  fi
done

log INFO "barrido: PASS=$PASS_BTN FAIL=$FAIL_BTN SKIP=$SKIP_BTN"

# ---------------------------------------------------------------------------
# Reconexion
# ---------------------------------------------------------------------------
section "check_controller: reconexion"
if (( NO_RECONNECT == 1 )); then
  _warn "reconexion" "omitida con --no-reconnect; el criterio de fase 0 no esta verificado"
else
  OLD_PATH="$CHOSEN"
  OLD_NAME="$DEV_NAME"
  since="$(date +%s)"
  log INFO "desenchufa el mando/receptor, espera 2s y vuelve a enchufarlo (o reconnecta por Bluetooth)."
  log INFO "pulsa Enter cuando quieras (antes o despues de reconectar); el script espera hasta ${RECONNECT_TIMEOUT}s a ver la desconexion y la reaparicion."
  if [[ ! -t 0 ]]; then
    _fail "reconexion" "sin terminal interactiva: ejecuta el script en la Pi con pantalla/teclado o con --yes y un operador presente"
    finish
  fi
  read -r _ reply || true
  NEW_PATH=""
  NEW_NAME=""
  DEADLINE=$(( $(date +%s) + RECONNECT_TIMEOUT ))
  GONE=0

  # Fase 1: esperar a que desaparezca el mando original. Se compara ruta+nombre
  # porque Linux suele reutilizar el mismo eventN al reconectar, y porque un
  # GameSir/mando multmodo puede volver con otro nombre en la misma ruta.
  log INFO "esperando la desconexion de $OLD_PATH ($OLD_NAME)..."
  while (( $(date +%s) < DEADLINE )); do
    present=0
    while IFS=$'\t' read -r d n; do
      if [[ "$d" == "$OLD_PATH" && "$n" == "$OLD_NAME" ]]; then
        present=1
        break
      fi
    done < <(discover_gamepads)
    if (( present == 0 )); then
      GONE=1
      break
    fi
    sleep 0.3
  done

  if (( GONE == 1 )); then
    # Fase 2: esperar a que reaparezca un mando; preferimos el mismo nombre,
    # pero se acepta otro (cambio de modo XInput/HID nativo, otro mando...).
    log INFO "desconexion detectada; esperando a que reaparezca el mando..."
    while (( $(date +%s) < DEADLINE )); do
      while IFS=$'\t' read -r d n; do
        [[ -n "$d" ]] || { continue; }
        if [[ -z "$NEW_PATH" ]]; then
          NEW_PATH="$d"
          NEW_NAME="$n"
        fi
        if [[ "$n" == "$OLD_NAME" ]]; then
          NEW_PATH="$d"
          NEW_NAME="$n"
          break
        fi
      done < <(discover_gamepads)
      [[ -n "$NEW_PATH" ]] && break
      sleep 0.5
    done
  else
    # No se llego a ver desaparecer: o no se desconecto, o fue tan rapido que
    # el sondeo no lo pillo. Solo se acepta si el kernel registro una
    # desconexion USB desde que se pidio la prueba.
    if have journalctl && journalctl -k --since "@$since" --no-pager 2>/dev/null | grep -qiE 'usb [^ ]+: USB disconnect|USB disconnect, device number'; then
      while IFS=$'\t' read -r d n; do
        if [[ "$d" == "$OLD_PATH" && "$n" == "$OLD_NAME" ]]; then
          NEW_PATH="$d"
          NEW_NAME="$n"
          break
        fi
      done < <(discover_gamepads)
      if [[ -n "$NEW_PATH" ]]; then
        _warn "reconexion:deteccion" "el mando no desaparecio lo suficiente para verlo por sondeo (reconexion muy rapida); el kernel si registro la desconexion USB"
      fi
    fi
    if [[ -z "$NEW_PATH" ]]; then
      _fail "reconexion" "no se detecto la desconexion del mando en ${RECONNECT_TIMEOUT}s; desenchufa y vuelve a enchufarlo cuando el script este esperando"
      finish
    fi
  fi

  if [[ -z "$NEW_PATH" ]]; then
    _fail "reconexion" "el mando desaparecio pero no reaparece como dispositivo evdev en ${RECONNECT_TIMEOUT}s; revisa energia del receptor, pareado y dmesg"
    finish
  fi

  if [[ "$NEW_PATH" == "$OLD_PATH" ]]; then
    log INFO "reaparece en la misma ruta ($NEW_PATH), normal si Linux reutiliza el numero de event"
  fi
  if [[ "$NEW_NAME" != "$OLD_NAME" ]]; then
    _warn "reconexion:identidad" "antes '$OLD_NAME', ahora '$NEW_NAME': el mando ha vuelto en otro modo (p. ej. XInput -> HID nativo) o es otro dispositivo; se valida igualmente"
  fi
  log INFO "reaparece en $NEW_PATH ($NEW_NAME)"
  if have journalctl; then
    if journalctl -k --since "@$since" --no-pager 2>/dev/null | grep -qiE "input:.*(gamepad|x-box|xbox|$OLD_NAME|$NEW_NAME)"; then
      _pass "reconexion:kernel" "kernel registro un nuevo dispositivo de entrada tras el reconectado"
    else
      _warn "reconexion:kernel" "no aparece una linea de kernel obvia para el reenumerado; la prueba funcional sigue siendo la fiable"
    fi
  fi

  # Prueba funcional rapida tras reconectar: A y Start.
  ok=1
  if ! probe_button "$NEW_PATH" "reconexion:a" "A tras reconectar" "304" "key"; then ok=0; fi
  if ! probe_button "$NEW_PATH" "reconexion:start" "Start tras reconectar" "315" "key"; then ok=0; fi
  if (( ok == 1 )); then
    _pass "reconexion" "$NEW_PATH responde a A y Start tras desconectar/reconectar"
  else
    _fail "reconexion" "$NEW_PATH no responde bien tras reconectar; revisa el pareado y el puerto del receptor"
  fi
fi

log INFO "fin del barrido. Revisa results.tsv y el log para el detalle."
finish