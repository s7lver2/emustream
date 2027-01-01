#!/usr/bin/env bash
# check_moonlight.sh - prueba Moonlight (Qt) contra Sunshine en el portatile y,
# si falla, Moonlight Embedded con fkms.
#
# Criterio de fase 0 (spec 8, "Moonlight"): jugable a 720p60 H.264, con RAM
# suficiente y vuelta limpia. Si Qt no supera la prueba, se prueba Embedded
# con fkms (modo auto por defecto).
#
# Se ejecuta en la Raspberry Pi (cliente Moonlight) contra el portatile que
# ejecuta Sunshine. No descarga ni distribuye juegos ni BIOS. La prueba de
# streaming consume red y CPU; no la lancenes mientras Ella juegue.
#
# En --dry-run no abre stream ni pide confirmaciones: registra DRYRUN y sale 0.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

HOST=""
APPID=""
MODE="qt"
FPS=60
WIDTH=1280
HEIGHT=720
BITRATE=20000          # kbps
DURATION=300
INTERVAL=5
MIN_FREE_MB=256
PAIR=1
PLAYABLE_CONFIRMED=0
AUDIO_CONFIRMED=0
FALLBACK=0
EMBEDDED_BIN="moonlight-embedded"
EMBEDDED_CONFIG="/etc/moonlight/moonlight.conf"
EMBEDDED_BIN_OVERRIDE=""
QT_BIN_OVERRIDE=""
PAIR_PIN=""

usage() {
  cat <<EOF
check_moonlight.sh - prueba streaming Moonlight <-> Sunshine (fase 0).

Uso:
  bash check_moonlight.sh --host IP|NOMBRE --appid ID [opciones]

Opciones:
  --host IP|NOMBRE       IP o nombre del portatile con Sunshine (obligatorio).
  --appid ID|NOMBRE     Id o nombre de la app en Sunshine (obligatorio).
  --mode qt|embedded|auto  qt=Moonlight Qt, embedded=Moonlight Embedded+fkms,
                          auto=prueba Qt y, si falla, Embedded (por defecto: qt).
  --fps N                FPS objetivo (por defecto: 60).
  --width N              Ancho (por defecto: 1280).
  --height N             Alto (por defecto: 720).
  --bitrate KBPS         Bitrate en kbps (por defecto: 20000 = 20 Mbps).
  --duration SEGUNDOS    Duracion del stream (por defecto: 300).
  --interval SEGUNDOS    Periodo de medida (por defecto: 5).
  --min-free-mb N        RAM libre minima durante el stream (por defecto: 256).
  --pair                 Empareja con Sunshine si hace falta (por defecto).
  --no-pair              No emparejar; falla si no esta pareado.
  --pair-pin PIN         PIN de 4 digitos para la CLI de Moonlight Qt (si la admite).
  --qt-bin RUTA          Binario de Moonlight Qt (por defecto: moonlight o moonlight-qt).
  --playable-confirmed   El operador ya confirma que fue jugable (no preguntar).
  --audio-confirmed     El operador ya confirma audio continuo (no preguntar).
  --fallback            En modo qt, probar Embedded si Qt falla.
  --embedded-bin RUTA    Binario de Moonlight Embedded (por defecto: moonlight-embedded).
  --embedded-config RUTA Config de Embedded (por defecto: /etc/moonlight/moonlight.conf).
  --dry-run              No abre stream ni pregunta; registra DRYRUN y sale 0.
  --yes, -y             No pregunta confirmaciones (las subjetivas siguen
                        requiriendo --playable-confirmed/--audio-confirmed).
  --help, -h             Esta ayuda.

Ejemplos:
  bash check_moonlight.sh --host 192.168.1.50 --appid 0 --mode auto --duration 300
  bash check_moonlight.sh --host laptop.local --appid "Juego" --mode qt --dry-run
  bash check_moonlight.sh --host 192.168.1.50 --appid 0 --mode embedded

Criterio:
  Stream estable al objetivo de resolucion/fps, temperatura < 60C, throttled 0x0,
  RAM libre >= --min-free-mb, sin underruns de audio y salida limpia. "Jugable"
  lo confirma el operador (o --playable-confirmed). Si Qt falla y --mode auto,
  se prueba Embedded con fkms; si ninguno supera la prueba, el resultado es FAIL.
EOF
}

while (( $# > 0 )); do
  case "$1" in
    --host) [[ $# -ge 2 ]] || { printf 'Falta el valor de --host\n' >&2; exit 2; }; HOST="$2"; shift 2 ;;
    --appid) [[ $# -ge 2 ]] || { printf 'Falta el valor de --appid\n' >&2; exit 2; }; APPID="$2"; shift 2 ;;
    --mode) [[ $# -ge 2 ]] || { printf 'Falta el valor de --mode\n' >&2; exit 2; }; MODE="$2"; shift 2 ;;
    --fps) [[ $# -ge 2 ]] || { printf 'Falta el valor de --fps\n' >&2; exit 2; }; FPS="$2"; shift 2 ;;
    --width) [[ $# -ge 2 ]] || { printf 'Falta el valor de --width\n' >&2; exit 2; }; WIDTH="$2"; shift 2 ;;
    --height) [[ $# -ge 2 ]] || { printf 'Falta el valor de --height\n' >&2; exit 2; }; HEIGHT="$2"; shift 2 ;;
    --bitrate) [[ $# -ge 2 ]] || { printf 'Falta el valor de --bitrate\n' >&2; exit 2; }; BITRATE="$2"; shift 2 ;;
    --duration) [[ $# -ge 2 ]] || { printf 'Falta el valor de --duration\n' >&2; exit 2; }; DURATION="$2"; shift 2 ;;
    --interval) [[ $# -ge 2 ]] || { printf 'Falta el valor de --interval\n' >&2; exit 2; }; INTERVAL="$2"; shift 2 ;;
    --min-free-mb) [[ $# -ge 2 ]] || { printf 'Falta el valor de --min-free-mb\n' >&2; exit 2; }; MIN_FREE_MB="$2"; shift 2 ;;
    --pair) PAIR=1; shift ;;
    --no-pair) PAIR=0; shift ;;
    --pair-pin) [[ $# -ge 2 ]] || { printf 'Falta el valor de --pair-pin\n' >&2; exit 2; }; PAIR_PIN="$2"; shift 2 ;;
    --qt-bin) [[ $# -ge 2 ]] || { printf 'Falta el valor de --qt-bin\n' >&2; exit 2; }; QT_BIN_OVERRIDE="$2"; shift 2 ;;
    --playable-confirmed) PLAYABLE_CONFIRMED=1; shift ;;
    --audio-confirmed) AUDIO_CONFIRMED=1; shift ;;
    --fallback) FALLBACK=1; shift ;;
    --embedded-bin) [[ $# -ge 2 ]] || { printf 'Falta el valor de --embedded-bin\n' >&2; exit 2; }; EMBEDDED_BIN_OVERRIDE="$2"; shift 2 ;;
    --embedded-config) [[ $# -ge 2 ]] || { printf 'Falta el valor de --embedded-config\n' >&2; exit 2; }; EMBEDDED_CONFIG="$2"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    --yes|-y) ASSUME_YES=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) printf 'Opcion no reconocida: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

case "$MODE" in qt|embedded|auto) ;; *) printf '--mode invalido: %s (usa qt, embedded o auto)\n' "$MODE" >&2; exit 2 ;; esac
USE_FALLBACK=0
if [[ "$MODE" == "auto" || "$FALLBACK" == "1" ]]; then USE_FALLBACK=1; fi
for v in "$FPS" "$WIDTH" "$HEIGHT" "$BITRATE" "$DURATION" "$INTERVAL" "$MIN_FREE_MB"; do
  [[ "$v" =~ ^[0-9]+$ ]] || { printf "Los valores numericos deben ser enteros (hay '%s')\n" "$v" >&2; exit 2; }
done
(( DURATION > 0 && INTERVAL > 0 && MIN_FREE_MB >= 0 && FPS > 0 && WIDTH > 0 && HEIGHT > 0 )) || { printf 'Parametros fuera de rango\n' >&2; exit 2; }

init_runtime "check_moonlight"
log INFO "host=$HOST appid=$APPID mode=$MODE ${FPS}fps ${WIDTH}x${HEIGHT} ${BITRATE}kbps duration=${DURATION}s dry_run=$DRY_RUN"

if [[ -n "$EMBEDDED_BIN_OVERRIDE" ]]; then
  EMBEDDED_BIN="$EMBEDDED_BIN_OVERRIDE"
fi

resolve_qt_bin() {
  if [[ -n "$QT_BIN_OVERRIDE" ]]; then printf '%s' "$QT_BIN_OVERRIDE"; return 0; fi
  if have moonlight; then printf 'moonlight'; return 0; fi
  if have moonlight-qt; then printf 'moonlight-qt'; return 0; fi
  return 1
}

# El paquete oficial moonlight-qt 6.x instala el binario "moonlight-qt", no
# "moonlight". Preferimos "moonlight" si existe y caemos a "moonlight-qt".
QT_BIN="$(resolve_qt_bin || true)"
QT_CMD_BIN="${QT_BIN:-moonlight}"

# ---------------------------------------------------------------------------
# Utilidades
# ---------------------------------------------------------------------------

read_temp() {
  local v=""
  if have vcgencmd; then
    v="$(vcgencmd measure_temp 2>/dev/null | sed -n 's/.*=\([0-9.]*\).*/\1/p' || true)"
  fi
  if [[ -z "$v" && -r /sys/class/thermal/thermal_zone0/temp ]]; then
    v="$(awk '{printf "%.1f", $1/1000}' /sys/class/thermal/thermal_zone0/temp 2>/dev/null || true)"
  fi
  printf '%s' "${v:-NA}"
}

read_throttled() {
  local v=""
  if have vcgencmd; then
    v="$(vcgencmd get_throttled 2>/dev/null | awk -F= '{print $2}' | tr -d '\r' || true)"
  fi
  printf '%s' "${v:-NA}"
}

# La CLI de Moonlight Qt inicializa Qt/SDL aunque solo se pida --help. Sin
# display usa EGLFS y cambia el modo de pantalla, asi que las ayudas se piden
# con el plugin "offscreen" y SDL de video dummy (no toca KMS/DRM). Se cachean
# porque en la Pi cada arranque de moonlight-qt tarda varios segundos.
QT_MAIN_HELP=""
QT_STREAM_HELP=""
QT_PAIR_HELP=""
QT_HELP_TIMEOUT="${MOONLIGHT_HELP_TIMEOUT:-120}"

# Carga la ayuda en la variable global correspondiente. Ojo: debe llamarse en
# el shell actual (no dentro de $(...)), o la cache se perderia en el subshell.
load_qt_help() {
  local what="$1"
  case "$what" in
    main)
      [[ -n "$QT_MAIN_HELP" ]] || \
        QT_MAIN_HELP="$(QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout "$QT_HELP_TIMEOUT" "$QT_CMD_BIN" --help 2>&1 || true)"
      ;;
    stream)
      [[ -n "$QT_STREAM_HELP" ]] || \
        QT_STREAM_HELP="$(QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout "$QT_HELP_TIMEOUT" "$QT_CMD_BIN" stream --help 2>&1 || true)"
      ;;
    pair)
      [[ -n "$QT_PAIR_HELP" ]] || \
        QT_PAIR_HELP="$(QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout "$QT_HELP_TIMEOUT" "$QT_CMD_BIN" pair --help 2>&1 || true)"
      ;;
  esac
}

stream_flags_supported() {
  local flag="$1"
  load_qt_help stream
  grep -qE -- "(^|[[:space:]])${flag}([[:space:]]|<|$)" <<<"$QT_STREAM_HELP"
}

build_qt_command() {
  # Salida: un array global QT_CMD. Moonlight Qt 6.x usa --resolution WxH y
  # --video-codec H.264; versiones anteriores usaban --width/--height y --codec.
  QT_CMD=("$QT_CMD_BIN" stream "$HOST" "$APPID" --fps "$FPS" --bitrate "$BITRATE")
  if stream_flags_supported --width; then
    QT_CMD+=(--width "$WIDTH" --height "$HEIGHT")
  elif stream_flags_supported --resolution; then
    QT_CMD+=(--resolution "${WIDTH}x${HEIGHT}")
  else
    WARN_NO_RESOLUTION=1
  fi
  if stream_flags_supported --codec; then
    QT_CMD+=(--codec h264)
  elif stream_flags_supported --video-codec; then
    QT_CMD+=(--video-codec H.264)
  else
    WARN_NO_CODEC=1
  fi
  # Moonlight Qt 6.x sin X11/Wayland: EGLFS sobre KMS/DRM. La app se tamano
  # completo en pantalla; no forzamos QT_QPA_PLATFORM para el stream real.
}

WARN_NO_RESOLUTION=0
WARN_NO_CODEC=0

check_host() {
  if [[ -z "$HOST" ]]; then
    _fail "host" "falta --host (IP o nombre del portatile con Sunshine)"
    return 1
  fi
  if [[ -z "$APPID" ]]; then
    _fail "appid" "falta --appid (id o nombre de la app en Sunshine)"
    return 1
  fi
  _pass "parametros" "host=$HOST appid=$APPID ${FPS}fps ${WIDTH}x${HEIGHT} ${BITRATE}kbps"
  return 0
}

check_moonlight_bin() {
  local bin="$1" label="$2"
  if [[ "$bin" == */* ]]; then
    if [[ -x "$bin" ]]; then
      _pass "dependencia:$label" "$bin"
      return 0
    fi
  elif have "$bin"; then
    _pass "dependencia:$label" "$(command -v "$bin")"
    return 0
  fi
  if (( DRY_RUN == 1 )); then
    _dryrun "dependencia:$label" "no esta instalado ($bin); en ejecucion real lo instalarias"
    return 1
  fi
  _fail "dependencia:$label" "falta el binario '$bin'; en la Pi instala Moonlight (Qt o Embedded segun el caso)"
  return 1
}

# Moonlight Qt 6.x ya no trae 'ping' (acciones: list, quit, stream, pair).
# Si hay ping se usa; si no, 'list <host>' sirve para saber si el host responde
# (y si estamos pareados). Se ejecuta con Qt offscreen/SDL dummy para no
# quedarse con KMS/DRM ni cambiar el modo de pantalla durante la consulta.
qt_probe() {
  local out="" rc=0
  [[ -n "$QT_BIN" ]] || return 1
  load_qt_help main
  if grep -qE '^[[:space:]]+ping([[:space:]]|$)' <<<"$QT_MAIN_HELP"; then
    QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout 20 "$QT_BIN" ping "$HOST" 2>&1
    return $?
  fi
  if grep -qE '^[[:space:]]+list([[:space:]]|$)' <<<"$QT_MAIN_HELP"; then
    out="$(QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout "${MOONLIGHT_LIST_TIMEOUT:-30}" "$QT_BIN" list "$HOST" 2>&1)" || rc=$?
    printf '%s' "$out"
    return "$rc"
  fi
  return 1
}

check_host_reach() {
  local out
  if [[ -z "$QT_BIN" ]]; then
    _warn "host:alcanzable" "no hay moonlight ni moonlight-qt para consultar el host; comprueba Sunshine y la red a mano"
    return 1
  fi
  if out="$(qt_probe)"; then
    _pass "host:alcanzable" "el host responde ($HOST)"
    return 0
  fi
  _warn "host:alcanzable" "consulta al host fallo para $HOST: $(printf '%s' "$out" | tr '\n' ' ' | cut -c1-300)"
  log INFO "comprueba que Sunshine esta escuchando en el portatile, la IP es correcta y el pareado esta hecho"
  return 1
}

ensure_paired() {
  local deadline tries=0
  if (( PAIR == 0 )); then
    _warn "pareo" "omitido con --no-pair"
    return 1
  fi
  if qt_probe >/dev/null 2>&1; then
    _pass "pareo" "el host ya esta pareado y responde"
    return 0
  fi
  if (( DRY_RUN == 1 )); then
    _dryrun "pareo" "ejecutaria 'moonlight pair $HOST' y esperaria la confirmation en el portatile"
    return 1
  fi
  if [[ -z "$QT_BIN" ]]; then
    _fail "pareo" "no hay moonlight ni moonlight-qt para emparejar; instala el cliente Moonlight"
    return 1
  fi
  if [[ ! -t 0 && -z "$PAIR_PIN" ]]; then
    _fail "pareo" "no hay terminal para ver el PIN del pareo; ejecuta en la Pi con terminal, pasa --pair-pin PIN o empareja a mano"
    return 1
  fi
  log INFO "emparejando $HOST: sigue el PIN que aparezca y metelo en Sunshine (interfaz web del portatil)"
  local -a pair_args=(pair "$HOST")
  load_qt_help pair
  if [[ -n "$PAIR_PIN" ]]; then
    if grep -qE '(^|[[:space:]])--pin([[:space:]]|<|$)' <<<"$QT_PAIR_HELP"; then
      pair_args+=(--pin "$PAIR_PIN")
    else
      _warn "pareo" "esta CLI de Moonlight no admite --pin; se usa el PIN aleatorio que muestre pair"
    fi
  fi
  if [[ -n "$PAIR_PIN" && ! -t 0 ]]; then
    log INFO "pareo sin terminal: si el PIN no se ve, usa --pair-pin con el PIN mostrado y metelo en Sunshine"
  fi
  QT_QPA_PLATFORM=offscreen SDL_VIDEODRIVER=dummy timeout "${MOONLIGHT_PAIR_TIMEOUT:-180}" "$QT_BIN" "${pair_args[@]}" 2>&1 | tee "$RESULTS_DIR/pair.log" || true
  deadline=$(( $(date +%s) + ${MOONLIGHT_PAIR_WAIT:-120} ))
  while (( $(date +%s) < deadline )); do
    if qt_probe >/dev/null 2>&1; then
      _pass "pareo" "emparejado y reachable tras la confirmacion"
      return 0
    fi
    sleep 2
    tries=$((tries + 1))
  done
  _fail "pareo" "no se pudo emparejar/verificar $HOST tras ${MOONLIGHT_PAIR_WAIT:-120}s; revisa Sunshine, IP y PIN"
  return 1
}

monitor_stream() {
  local end="$1" out="$2" interval="$3" temp th free
  while (( $(date +%s) < end )); do
    temp="$(read_temp)"
    th="$(read_throttled)"
    free="$(free_available_mb 2>/dev/null || echo NA)"
    printf '%s\t%s\t%s\t%s\n' "$(date -u +%H:%M:%S)" "$temp" "$th" "$free" >>"$out"
    sleep "$interval"
  done
}

# run_stream LABEL CMD...
# Devuelve 0 si el stream durio lo pedido, salio limpio y no hay datos fatales.
# Establece STREAM_DETAIL con el resumen y STREAM_OK_EXTRA (1 si todo criterio).
run_stream() {
  local label="$1"; shift
  local log="$RESULTS_DIR/${label}.log" samples="$RESULTS_DIR/${label}.samples"
  local t0 end mon emu rc=0 alive=1 waited=0 max_temp="" th_bad=0 final_th="" min_free=""
  local underruns="" kernel_ok=1 clean=1

  : >"$log"
  : >"$samples"
  t0=$(date +%s)
  end=$((t0 + DURATION))
  log INFO "[$label] comando: $(printf '%q ' "$@")"
  "$@" >"$log" 2>&1 &
  emu=$!
  monitor_stream "$end" "$samples" "$INTERVAL" &
  mon=$!

  while (( $(date +%s) < end )); do
    if ! kill -0 "$emu" 2>/dev/null; then
      alive=0
      break
    fi
    sleep 2
  done
  if (( alive == 1 )); then
    log INFO "[$label] duracion alcanzada; enviando SIGINT para salir limpio"
    kill -INT "$emu" 2>/dev/null || true
  fi
  while kill -0 "$emu" 2>/dev/null && (( waited < 20 )); do
    sleep 1
    waited=$((waited + 1))
  done
  if kill -0 "$emu" 2>/dev/null; then
    log WARN "[$label] no salio con SIGINT; se envia SIGTERM"
    kill -TERM "$emu" 2>/dev/null || true
    sleep 3
    if kill -0 "$emu" 2>/dev/null; then
      kill -KILL "$emu" 2>/dev/null || true
      clean=0
    fi
  fi
  wait "$emu" 2>/dev/null || rc=$?
  kill "$mon" 2>/dev/null || true
  wait "$mon" 2>/dev/null || true

  max_temp="$(awk -F'\t' '$2 ~ /^[0-9]+([.][0-9]+)?$/ {if (m=="" || $2+0 > m+0) m=$2} END {if (m=="") print ""; else print m}' "$samples")"
  th_bad="$(awk -F'\t' '$3 ~ /^0x[0-9a-fA-F]+$/ && $3 != "0x0" {c++} END {print c+0}' "$samples")"
  final_th="$(awk -F'\t' 'NF>=3 {last=$3} END {print last}' "$samples")"
  min_free="$(awk -F'\t' '$4 ~ /^[0-9]+$/ {if (m=="" || $4+0 < m+0) m=$4} END {if (m=="") print ""; else print m}' "$samples")"
  if underruns="$(kernel_underruns_since "$t0")"; then
    kernel_ok=0
  else
    kernel_ok=1
  fi

  STREAM_DETAIL="$(printf 'duracion=%ss rc=%s max_temp=%sC throttled_final=%s muestras_th!=0x0=%s min_free=%sMB underruns=%s limpio=%s' \
    "$DURATION" "$rc" "${max_temp:-?}" "${final_th:-NA}" "$th_bad" "${min_free:-?}" \
    "$(if [[ -n "$underruns" ]]; then printf 'si'; else printf 'no/disponible'; fi)" "$clean")"

  if (( alive == 0 )); then
    STREAM_DETAIL="el proceso termino antes de los ${DURATION}s (rc=$rc); no se completo la sesion"
    return 1
  fi
  if (( clean == 0 )); then
    STREAM_DETAIL="$STREAM_DETAIL; no se podo cerrar el proceso"
    return 1
  fi
  if (( rc != 0 && rc != 130 )); then
    STREAM_DETAIL="$STREAM_DETAIL; rc no valido ($rc)"
    return 1
  fi
  if [[ -n "$max_temp" ]] && awk -v t="$max_temp" 'BEGIN {exit !(t >= 60)}'; then
    STREAM_DETAIL="$STREAM_DETAIL; temperatura maxima ${max_temp}C >= 60C"
    return 1
  fi
  if (( th_bad > 0 )); then
    STREAM_DETAIL="$STREAM_DETAIL; throttled != 0x0 en $th_bad muestras (final ${final_th:-NA})"
    return 1
  fi
  if [[ -n "$min_free" ]] && (( min_free < MIN_FREE_MB )); then
    STREAM_DETAIL="$STREAM_DETAIL; RAM libre minima ${min_free}MB < ${MIN_FREE_MB}MB"
    return 1
  fi
  if (( kernel_ok == 0 )) && [[ -n "$underruns" ]]; then
    STREAM_DETAIL="$STREAM_DETAIL; underruns/xrun de audio: $(printf '%s' "$underruns" | tr '\n' ' ' | cut -c1-400)"
    return 1
  fi
  if (( kernel_ok != 0 )); then
    log WARN "[$label] no se pudo leer el kernel para underruns; la confirmacion de audio es la evidencia restante"
  fi
  if (( PLAYABLE_CONFIRMED == 0 )); then
    if [[ ! -t 0 ]]; then
      STREAM_DETAIL="$STREAM_DETAIL; falta confirmacion operadora de jugabilidad (usa --playable-confirmed)"
      return 1
    fi
    local ans=""
    printf '\n>>> ¿Jugaste fluido a %sx%s@%s durante los %ss, sin cortes? [s/n] ' "$WIDTH" "$HEIGHT" "$FPS" "$DURATION"
    read -r ans || true
    case "${ans,,}" in
      s|si|yes|y) PLAYABLE_CONFIRMED=1 ;;
      *) STREAM_DETAIL="$STREAM_DETAIL; el operador no confirmo jugabilidad"
         return 1 ;;
    esac
  fi
  if (( AUDIO_CONFIRMED == 0 )); then
    if [[ -t 0 ]]; then
      local ans2=""
      printf '>>> ¿Audio continuo sin silencios ni cortes? [s/n] '
      read -r ans2 || true
      case "${ans2,,}" in s|si|yes|y) AUDIO_CONFIRMED=1 ;; *) log WARN "[$label] audio no confirmado por el operador" ;; esac
    else
      log WARN "[$label] audio no confirmado (sin terminal y sin --audio-confirmed); se acepta con la advertencia"
    fi
  fi
  if (( WARN_NO_RESOLUTION == 1 )); then
    log WARN "[$label] la CLI no expone --width/--height; verifica en la app que el stream sea ${WIDTH}x${HEIGHT}"
  fi
  if (( WARN_NO_CODEC == 1 )); then
    log WARN "[$label] la CLI no expone --codec; verifica en la app que el codec sea H.264"
  fi
  return 0
}

check_embedded_config() {
  if [[ ! -f "$EMBEDDED_CONFIG" ]]; then
    _warn "embedded:config" "no existe $EMBEDDED_CONFIG; usa --embedded-config o revisa la ruta de tu instalacion"
    return 1
  fi
  if grep -qi 'fkms' "$EMBEDDED_CONFIG"; then
    _pass "embedded:fkms" "se encontro fkms en $EMBEDDED_CONFIG"
    return 0
  fi
  _warn "embedded:fkms" "no aparece fkms en $EMBEDDED_CONFIG; la build puede usar otra clave. Verifica el backend de video antes de confiar en el fallback"
  return 1
}

embedded_command() {
  EMB_CMD=("$EMBEDDED_BIN")
  if have "$EMBEDDED_BIN" && "$EMBEDDED_BIN" --help 2>&1 | grep -q -- '--config'; then
    EMB_CMD+=(--config "$EMBEDDED_CONFIG")
  fi
}

# ---------------------------------------------------------------------------
# Modo seco
# ---------------------------------------------------------------------------
if (( DRY_RUN == 1 )); then
  section "check_moonlight: dry-run"
  check_host || true
  check_moonlight_bin "$QT_CMD_BIN" qt || true
  check_moonlight_bin "$EMBEDDED_BIN" embedded || true
  build_qt_command
  _dryrun "stream-qt" "ejecutaria: $(printf '%q ' "${QT_CMD[@]}") durante ${DURATION}s y mediria temp/throttled/RAM"
  if [[ "$MODE" == "auto" || "$FALLBACK" == "1" ]]; then
    embedded_command
    _dryrun "stream-embedded" "ejecutaria: $(printf '%q ' "${EMB_CMD[@]}") con config $EMBEDDED_CONFIG si Qt falla"
  fi
  _dryrun "pareo" "ejecutaria 'moonlight pair $HOST' si no esta pareado"
  finish
fi

# ---------------------------------------------------------------------------
# Ejecucion real
# ---------------------------------------------------------------------------
rc=0
section "check_moonlight: preflight"
check_host || true
if have vcgencmd; then _pass "dependencia:vcgencmd" "$(command -v vcgencmd)"; else _warn "dependencia:vcgencmd" "sin vcgencmd: la termica/throttling se leera de /sys o quedaran sin medir"; fi
if have free; then _pass "dependencia:free" "$(command -v free)"; else _warn "dependencia:free" "sin free: la libreria de RAM se tomara de /proc/meminfo si es posible"; fi

if ! check_host_reach; then
  log INFO "aunque la consulta al host falle, el pareo puede arreglarlo; se continua si hay moonlight"
fi
if ! ensure_paired; then
  _fail "pareo" "no se pudo asegurar el pareo con Sunshine; sin eso no hay stream valido"
  finish
fi

if [[ "$MODE" == "embedded" ]]; then
  section "check_moonlight: embedded/fkms"
  check_embedded_config || true
  if ! check_moonlight_bin "$EMBEDDED_BIN" embedded; then finish; fi
  embedded_command
  if run_stream "embedded" "${EMB_CMD[@]}"; then
    _pass "moonlight-embedded" "$STREAM_DETAIL"
  else
    _fail "moonlight-embedded" "$STREAM_DETAIL"
  fi
  finish
fi

# Modo qt o auto: primero Qt.
section "check_moonlight: Moonlight Qt"
if ! check_moonlight_bin "$QT_CMD_BIN" qt; then
  if (( USE_FALLBACK == 0 )); then
    _fail "moonlight" "falta Moonlight Qt y el fallback esta desactivado (usa --mode auto o --fallback)"
    finish
  fi
  if ! have "$EMBEDDED_BIN"; then
    _fail "moonlight" "falta Moonlight Qt y no hay binario de Moonlight Embedded ($EMBEDDED_BIN)"
    finish
  fi
  WARN_NO_RESOLUTION=0
  WARN_NO_CODEC=0
  log INFO "Moonlight Qt no esta; se probara Embedded/fkms"
  embedded_command
  if run_stream "embedded" "${EMB_CMD[@]}"; then
    _pass "moonlight-embedded" "$STREAM_DETAIL"
    log INFO "El fallback Embedded/fkms supero la prueba"
  else
    _fail "moonlight" "Qt no esta disponible y Embedded no supero la prueba: $STREAM_DETAIL"
  fi
  finish
fi

build_qt_command
log INFO "comando Qt: $(printf '%q ' "${QT_CMD[@]}")"
if (( WARN_NO_RESOLUTION == 1 )); then
  log WARN "la CLI no expone --width/--height; la resolucion se tomara de la configuracion del cliente"
fi
if (( WARN_NO_CODEC == 1 )); then
  log WARN "la CLI no expone --codec ni --video-codec; verifica H.264 en la app Moonlight"
fi

if run_stream "qt" "${QT_CMD[@]}"; then
  _pass "moonlight-qt" "$STREAM_DETAIL"
  if [[ "$MODE" == "auto" || "$FALLBACK" == "1" ]]; then
    log INFO "Qt supero la prueba; no se usa el fallback Embedded"
  fi
  finish
fi

# Qt fallo. En auto/fallback se prueba Embedded.
if (( USE_FALLBACK == 0 )); then
  _fail "moonlight-qt" "$STREAM_DETAIL"
  finish
fi

_warn "moonlight-qt" "Qt no supero la prueba: $STREAM_DETAIL"
if ! have "$EMBEDDED_BIN"; then
  _fail "moonlight" "Qt fallo y no hay binario de Moonlight Embedded ($EMBEDDED_BIN); el fallback del spec no esta disponible"
  finish
fi
section "check_moonlight: fallback Embedded/fkms"
check_embedded_config || true
embedded_command
if run_stream "embedded" "${EMB_CMD[@]}"; then
  _pass "moonlight-embedded" "$STREAM_DETAIL"
  log INFO "El fallback Embedded con fkms supero la prueba; queda documentado el resultado de Qt como previo"
else
  _fail "moonlight" "Qt y Embedded no superaron la prueba. Qt: $STREAM_DETAIL"
fi
finish