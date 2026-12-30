#!/usr/bin/env bash
# check_power.sh - alimentacion, temperatura y throttling en Raspberry Pi OS Lite.
#
# Criterio de fase 0 (spec 8, "Temperatura y corriente"):
#   menos de 60 C y "vcgencmd get_throttled" = 0x0.
#
# Mide en reposo y, con --stress, bajo carga CPU. No usa juegos ni BIOS.
# La Pi 3B+ no expone la corriente de entrada: el indicador fiable de
# alimentacion insuficiente es el bit de under-voltage de get_throttled y los
# mensajes del kernel. El test de carga es una sondeo termico rapido; la
# verificacion real la hace la sesion de 15 min de check_emulators.sh.
#
# En --dry-run no ejecuta nada, registra DRYRUN y sale 0.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

MAX_TEMP=60
INTERVAL=5
STRESS=0
LOAD_JOBS=0

usage() {
  cat <<EOF
check_power.sh - verifica temperatura, alimentacion y throttling de la consola.

Uso:
  bash check_power.sh [opciones]

Opciones:
  --max-temp GRADOS     Limite de temperatura (por defecto: 60).
  --interval SEGUNDOS   Periodo de medida (por defecto: 5).
  --stress SEGUNDOS     Carga CPU durante N segundos (por defecto: 0 = no).
  --jobs N              Trabajadores de carga (por defecto: nproc).
  --dry-run             No ejecuta; prepara la prueba y registra DRYRUN.
  --yes, -y            No pregunta confirmaciones (este script no pregunta).
  --help, -h            Esta ayuda.

Ejemplos:
  bash check_power.sh
  bash check_power.sh --stress 300 --interval 5
  bash check_power.sh --max-temp 60 --stress 120 --dry-run

Criterio:
  Temperatura maxima < ${MAX_TEMP}C y get_throttled = 0x0 (en reposo y, si se
  pide, durante la carga). Cualquier bit distinto de 0 es un FAIL con el bit
  decodedo; el under-voltage apunta a cable/adaptador, no al juguete.
EOF
}

while (( $# > 0 )); do
  case "$1" in
    --max-temp) [[ $# -ge 2 ]] || { printf 'Falta el valor de --max-temp\n' >&2; exit 2; }; MAX_TEMP="$2"; shift 2 ;;
    --interval) [[ $# -ge 2 ]] || { printf 'Falta el valor de --interval\n' >&2; exit 2; }; INTERVAL="$2"; shift 2 ;;
    --stress)   [[ $# -ge 2 ]] || { printf 'Falta el valor de --stress\n' >&2; exit 2; }; STRESS="$2"; shift 2 ;;
    --jobs)     [[ $# -ge 2 ]] || { printf 'Falta el valor de --jobs\n' >&2; exit 2; }; LOAD_JOBS="$2"; shift 2 ;;
    --dry-run)  DRY_RUN=1; shift ;;
    --yes|-y)   ASSUME_YES=1; shift ;;
    --help|-h)  usage; exit 0 ;;
    *) printf 'Opcion no reconocida: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

[[ "$MAX_TEMP" =~ ^[0-9]+$ ]] && (( MAX_TEMP > 0 && MAX_TEMP < 120 )) || { printf '--max-temp debe ser un entero entre 1 y 119\n' >&2; exit 2; }
[[ "$INTERVAL" =~ ^[0-9]+$ ]] && (( INTERVAL > 0 )) || { printf '--interval debe ser un entero positivo\n' >&2; exit 2; }
[[ "$STRESS" =~ ^[0-9]+$ ]] && (( STRESS >= 0 )) || { printf '--stress debe ser un entero no negativo\n' >&2; exit 2; }
[[ "$LOAD_JOBS" =~ ^[0-9]+$ ]] || { printf '--jobs debe ser un entero no negativo\n' >&2; exit 2; }

init_runtime "check_power"
log INFO "max_temp=${MAX_TEMP}C intervalo=${INTERVAL}s stress=${STRESS}s jobs=${LOAD_JOBS:-auto} dry_run=$DRY_RUN"

PI_MODEL=""
if [[ -r /proc/device-tree/model ]]; then
  PI_MODEL="$(tr -d '\000' < /proc/device-tree/model 2>/dev/null || true)"
fi
ARCH="$(uname -m 2>/dev/null || echo desconocido)"
RAM_MB="$(awk '/^MemTotal:/ {printf "%d", $2/1024; found=1} END {if (!found) print ""}' /proc/meminfo 2>/dev/null || true)"
log INFO "modelo=${PI_MODEL:-desconocido} arquitectura=$ARCH RAM_total=${RAM_MB:-?}MB"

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

# decode_throttled HEX -> texto con los bits activos. Siempre devuelve 0.
decode_throttled() {
  local hex="${1:-}" val=0 unknown=0 bit desc
  local -a known_mask
  if [[ ! "$hex" =~ ^0[xX][0-9a-fA-F]+$ ]]; then
    printf 'valor no valido (%s); no se pudo decodificar' "${hex:-vacío}"
    return 0
  fi
  val=$((hex))
  # bits 0-3 (activos) y 16-19 (ocurridos), segun la documentacion de Raspberry Pi.
  local -a labels=(
    "0x1:alimentacion insuficiente (under-voltage): revisa cable, adaptador y origen"
    "0x2:frecuencia de CPU limitada por under-voltage"
    "0x4:throttling activo ahora mismo"
    "0x8:límite suave de temperatura activo"
    "0x10000:under-voltage ha ocurrido antes en el arranque"
    "0x20000:limitacion de frecuencia por voltaje ha ocurrido antes"
    "0x40000:throttling ha ocurrido antes en el arranque"
    "0x80000:límite suave de temperatura ha ocurrido antes"
  )
  local out="" bit desc
  for spec in "${labels[@]}"; do
    bit="${spec%%:*}"
    desc="${spec#*:}"
    if (( val & bit )); then
      out+="${desc:-}; "
    fi
  done
  if [[ -n "$out" ]]; then
    printf '%s' "${out%; }"
    return 0
  fi
  known_mask=$(( 0xF | 0xFFFF0000 ))
  unknown=$(( val & ~known_mask ))
  if (( unknown != 0 )); then
    printf 'bits no reconocidos: 0x%X' "$unknown"
  else
    printf '0x0'
  fi
  return 0
}

monitor_power() {
  local end="$1" out="$2" interval="$3" temp th
  while (( $(date +%s) < end )); do
    temp="$(read_temp)"
    th="$(read_throttled)"
    printf '%s\t%s\t%s\n' "$(date -u +%H:%M:%S)" "$temp" "$th" >>"$out"
    sleep "$interval"
  done
}

check_hardware() {
  if [[ -z "$PI_MODEL" ]]; then
    _fail "hardware:pi" "no se encontro /proc/device-tree/model: no parece una Raspberry Pi; las medidas no son validas para la fase 0"
    return 1
  fi
  if [[ "$ARCH" != "aarch64" && "$ARCH" != "armv7l" ]]; then
    _fail "hardware:arch" "arquitectura $ARCH, no ARM (aarch64/armv7l); no es la consola prevista"
    return 1
  fi
  if [[ "$PI_MODEL" != *"3B+"* && "$PI_MODEL" != *"3 Model B Plus"* ]]; then
    _warn "hardware:modelo" "modelo detectado: ${PI_MODEL}; la especificacion pide Pi 3B+ (1 GB). Las medidas pueden no ser comparables"
  else
    _pass "hardware:pi" "${PI_MODEL} (${ARCH}, RAM ${RAM_MB:-?}MB)"
  fi
  if [[ -n "$RAM_MB" && "$RAM_MB" -lt 900 ]]; then
    _warn "ram" "RAM total ${RAM_MB}MB: la consola debe tener 1024MB para el objetivo de 1GB"
  fi
  return 0
}

check_dependencies() {
  if have vcgencmd; then
    _pass "dependencia:vcgencmd" "$(command -v vcgencmd)"
  elif (( DRY_RUN == 1 )); then
    _dryrun "dependencia:vcgencmd" "no esta instalado; en ejecucion real instala raspi-utils"
  else
    _fail "dependencia:vcgencmd" "falta vcgencmd; instala raspi-utils (sudo apt install raspi-utils)"
  fi
  if have journalctl; then
    _pass "dependencia:journalctl" "$(command -v journalctl)"
  elif (( DRY_RUN == 1 )); then
    _dryrun "dependencia:journalctl" "no hay journalctl; se omitira la revisión de mensajes del kernel"
  else
    _warn "dependencia:journalctl" "falta journalctl; no se revisaran mensajes del kernel"
  fi
}

check_idle() {
  local temp th
  temp="$(read_temp)"
  th="$(read_throttled)"
  log INFO "medida en reposo: temp=${temp}C throttled=${th}"

  if [[ "$temp" == "NA" ]]; then
    _fail "temperatura:reposo" "no se pudo leer la temperatura (vcgencmd y /sys/class/thermal ausentes o ilegibles)"
  elif awk -v t="$temp" -v m="$MAX_TEMP" 'BEGIN {exit !(t >= m)}'; then
    _fail "temperatura:reposo" "${temp}C >= ${MAX_TEMP}C en reposo; revisa disipador, ventilacion y que no haya otra carga"
  else
    _pass "temperatura:reposo" "${temp}C (limite ${MAX_TEMP}C)"
  fi

  if [[ "$th" == "NA" ]]; then
    _fail "throttled:reposo" "no se pudo leer vcgencmd get_throttled"
  elif [[ "${th,,}" == "0x0" || "${th,,}" == "0x00000000" ]]; then
    _pass "throttled:reposo" "0x0"
  else
    _fail "throttled:reposo" "no es 0x0: $(decode_throttled "$th")"
  fi

  # Cruce con el sensor de thermal_zone (no todas las imagenes exponen el mismo).
  if [[ -r /sys/class/thermal/thermal_zone0/temp && "$temp" != "NA" ]] && have awk; then
    local sys_temp
    sys_temp="$(awk '{printf "%.1f", $1/1000}' /sys/class/thermal/thermal_zone0/temp 2>/dev/null || true)"
    if [[ "$sys_temp" != "NA" && -n "$sys_temp" ]]; then
      local diff
      diff="$(awk -v a="$temp" -v b="$sys_temp" 'BEGIN {d=a-b; if (d<0) d=-d; printf "%.1f", d}')"
      if awk -v d="$diff" 'BEGIN {exit !(d > 10)}'; then
        _warn "temperatura:crosscheck" "vcgencmd=${temp}C vs thermal_zone0=${sys_temp}C (diferencia ${diff}C); puede ser otro sensor o un sensor roto"
      else
        _pass "temperatura:crosscheck" "vcgencmd=${temp}C vs thermal_zone0=${sys_temp}C"
      fi
    fi
  fi

  # Mensajes historicos del kernel: el bit actual manda, pero un bajo voltaje
  # previo ya es una pista sobre cable/adaptador.
  if have journalctl; then
    local msgs
    msgs="$(journalctl -k -b --no-pager 2>/dev/null | grep -iE 'under-voltage|voltage normalised' | tail -n 5 || true)"
    if [[ -n "$msgs" ]]; then
      _warn "kernel:alimentacion" "hay mensajes de bajo voltaje en el arranque/sesion: $(printf '%s' "$msgs" | tr '\n' ' ')"
    else
      _pass "kernel:alimentacion" "sin mensajes de under-voltage en el boot actual"
    fi
  fi

  # Estabilidad basica: OOM en el boot actual indicaria presion de memoria,
  # no de alimentacion, pero afecta a la utilidad de la prueba.
  if have journalctl; then
    local oom
    oom="$(journalctl -k -b --no-pager 2>/dev/null | grep -i 'out of memory' | tail -n 3 || true)"
    if [[ -n "$oom" ]]; then
      _warn "kernel:oom" "OOM killer en el boot actual: $(printf '%s' "$oom" | tr '\n' ' ')"
    fi
  fi
}

run_stress_test() {
  local seconds="$1" jobs="$2" samples="$RESULTS_DIR/power-samples.tsv" t0 end mon rc=0 p
  local max_temp th_bad final_th elapsed

  if (( seconds <= 0 )); then
    _skip "carga" "no se ejecuto --stress; la sesion de 15 min de check_emulators.sh mide temperatura y throttling en condiciones reales"
    return 0
  fi

  : >"$samples"
  t0=$(date +%s)
  end=$((t0 + seconds))
  if (( jobs <= 0 )); then
    jobs="$(nproc 2>/dev/null || echo 4)"
  fi
  log INFO "carga CPU: ${jobs} trabajadores durante ${seconds}s (no jugar ni usar la tele durante esta prueba)"
  local -a pids=()
  local i
  for ((i=1; i<=jobs; i++)); do
    ( while (( $(date +%s) < end )); do :; done ) &
    pids+=("$!")
  done

  monitor_power "$end" "$samples" "$INTERVAL" &
  mon=$!

  for p in "${pids[@]}"; do
    wait "$p" 2>/dev/null || true
  done
  kill "$mon" 2>/dev/null || true
  wait "$mon" 2>/dev/null || true
  elapsed=$(( $(date +%s) - t0 ))

  max_temp="$(awk -F'\t' '$2 ~ /^[0-9]+([.][0-9]+)?$/ {if (m=="" || $2+0 > m+0) m=$2} END {if (m=="") print ""; else print m}' "$samples")"
  th_bad="$(awk -F'\t' '$3 ~ /^0x[0-9a-fA-F]+$/ && $3 != "0x0" {c++} END {print c+0}' "$samples")"
  final_th="$(awk -F'\t' 'NF>=3 {last=$3} END {print last}' "$samples")"

  log INFO "carga terminada: ${elapsed}s (objetivo ${seconds}s), max_temp=${max_temp:-?}C, throttled_final=${final_th:-NA}, muestras_con_bit=$(( th_bad > 0 ? 1 : 0 ))"

  local ok=1
  local -a reasons=()
  if (( elapsed < seconds - 5 )); then
    ok=0
    reasons+=("la carga dur ${elapsed}s, menos de ${seconds}s")
  fi
  if [[ -z "$max_temp" ]]; then
    ok=0
    reasons+=("no se pudo medir temperatura durante la carga")
  elif awk -v t="$max_temp" -v m="$MAX_TEMP" 'BEGIN {exit !(t >= m)}'; then
    ok=0
    reasons+=("temperatura maxima ${max_temp}C >= ${MAX_TEMP}C durante la carga")
  fi
  if (( th_bad > 0 )); then
    ok=0
    reasons+=("throttled distinto de 0x0 en ${th_bad} muestras (final ${final_th:-NA})")
  fi

  if (( ok == 1 )); then
    _pass "carga" "${seconds}s de carga con ${jobs} trabajadores; max=${max_temp}C; throttled final=${final_th:-NA}"
  else
    _fail "carga" "$(printf '%s; ' "${reasons[@]}")"
  fi
}

if (( DRY_RUN == 1 )); then
  section "check_power: dry-run"
  _dryrun "hardware:pi" "leeria /proc/device-tree/model y uname -m"
  _dryrun "dependencia:vcgencmd" "ejecutaria vcgencmd measure_temp y vcgencmd get_throttled"
  _dryrun "temperatura:reposo" "compararia la medida contra ${MAX_TEMP}C"
  _dryrun "throttled:reposo" "compararia get_throttled contra 0x0 y decodificaria los bits"
  _dryrun "carga" "ejecutaria ${LOAD_JOBS:-$(nproc 2>/dev/null || echo 4)} trabajadores durante ${STRESS}s y mediria cada ${INTERVAL}s"
  _dryrun "kernel:alimentacion" "revistraria journalctl -k -b bajo-voltage/voltage normalised"
  finish
fi

rc=0
section "check_power: preflight"
check_hardware || true
check_dependencies || true

section "check_power: reposo"
check_idle || true

section "check_power: carga"
run_stress_test "$STRESS" "$LOAD_JOBS" || true

log INFO "criterio: temperatura < ${MAX_TEMP}C y throttled = 0x0"
log INFO "nota: la Pi 3B+ no expone corriente de entrada; el under-voltage es el indicador de alimentacion"
finish