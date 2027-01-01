#!/usr/bin/env bash
# common.sh - utilidades compartidas de los scripts de fase 0 de emustream.
#
# Este archivo se "sourcea"; no se ejecuta directamente.
#
# Convenciones:
#   - La salida del operador va a stdout y también a LOG_FILE.
#   - Cada comprobación se anota en results.tsv como:
#       timestamp  ESTADO  comprobacion  detalle
#     Estados: PASS, FAIL, WARN, SKIP, DRYRUN.
#   - Códigos de salida: 0 sin fallos (DRYRUN/SKIP permitidos), 1 con al menos
#     un FAIL, 2 de uso o error de configuración.
#
# Los scripts de fase 0 están pensados para Raspberry Pi OS Lite (bash 5).
# No contienen contraseñas, claves WiFi ni tokens; no escriben secretos.

set -euo pipefail

PHASE0_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
: "${RESULTS_DIR:=$PHASE0_DIR/results}"
: "${LOG_DIR:=$PHASE0_DIR/logs}"
RUN_ID="${RUN_ID:-$(date -u +%Y%m%dT%H%M%SZ)}"
LOG_FILE="${LOG_FILE:-$LOG_DIR/phase0-$RUN_ID.log}"
RESULTS_TSV="${RESULTS_TSV:-$RESULTS_DIR/results.tsv}"
DRY_RUN="${DRY_RUN:-0}"
ASSUME_YES="${ASSUME_YES:-0}"
QUIET="${QUIET:-0}"

PASS_COUNT=0
FAIL_COUNT=0
WARN_COUNT=0
SKIP_COUNT=0
DRYRUN_COUNT=0

now_iso() {
  date -u +%Y-%m-%dT%H:%M:%SZ
}

have() {
  command -v "$1" >/dev/null 2>&1
}

is_root() {
  [[ "${EUID:-$(id -u)}" -eq 0 ]]
}

log() {
  local level="${1:-INFO}"
  shift || true
  local line
  line="$(date -u +%H:%M:%S) [$level] $*"
  printf '%s\n' "$line"
  printf '%s\n' "$line" >>"$LOG_FILE" 2>/dev/null || true
}

section() {
  log INFO "------------------------------------------------------------"
  log INFO "$*"
  log INFO "------------------------------------------------------------"
}

# Inicializa directorios y log. Debe llamarse antes de record/pass/finish.
init_runtime() {
  local title="$1"
  # Por SSH, XDG_RUNTIME_DIR suele venir vacio; Moonlight/SDL/PipeWire lo
  # necesitan para el socket de audio y el bus de sesion del usuario.
  if [[ -z "${XDG_RUNTIME_DIR:-}" && -d "/run/user/$(id -u)" ]]; then
    export XDG_RUNTIME_DIR="/run/user/$(id -u)"
  fi
  mkdir -p "$RESULTS_DIR" "$LOG_DIR" 2>/dev/null || true
  if ! : >>"$LOG_FILE" 2>/dev/null; then
    LOG_FILE="/dev/null"
  fi
  export LOG_FILE RESULTS_DIR RESULTS_TSV
  : >>"$RESULTS_TSV" 2>/dev/null || true
  log INFO "=== $title | run=$RUN_ID | host=$(hostname 2>/dev/null || echo desconocido) ==="
  log INFO "dry_run=$DRY_RUN asumir_si=$ASSUME_YES resultados=$RESULTS_DIR log=$LOG_FILE"
}

record() {
  local status="$1" check="$2" detail="${3:-}"
  detail="${detail//$'\t'/ }"
  detail="${detail//$'\n'/ }"
  printf '%s\t%s\t%s\t%s\n' "$(now_iso)" "$status" "$check" "$detail" >>"$RESULTS_TSV" 2>/dev/null || true
}

_pass() {
  local check="$1" detail="${2:-}"
  PASS_COUNT=$((PASS_COUNT + 1))
  record PASS "$check" "$detail"
  printf 'PASS  %s - %s\n' "$check" "$detail"
}

_fail() {
  local check="$1" detail="${2:-}"
  FAIL_COUNT=$((FAIL_COUNT + 1))
  record FAIL "$check" "$detail"
  printf 'FAIL  %s - %s\n' "$check" "$detail"
}

_warn() {
  local check="$1" detail="${2:-}"
  WARN_COUNT=$((WARN_COUNT + 1))
  record WARN "$check" "$detail"
  printf 'WARN  %s - %s\n' "$check" "$detail"
}

_skip() {
  local check="$1" detail="${2:-}"
  SKIP_COUNT=$((SKIP_COUNT + 1))
  record SKIP "$check" "$detail"
  printf 'SKIP  %s - %s\n' "$check" "$detail"
}

_dryrun() {
  local check="$1" detail="${2:-}"
  DRYRUN_COUNT=$((DRYRUN_COUNT + 1))
  record DRYRUN "$check" "$detail"
  printf 'DRYRUN  %s - %s\n' "$check" "$detail"
}

# finish cierra el script con el código de resultado adecuado.
finish() {
  local rc=0
  if (( FAIL_COUNT > 0 )); then
    rc=1
  fi
  log INFO "Resumen: PASS=$PASS_COUNT FAIL=$FAIL_COUNT WARN=$WARN_COUNT SKIP=$SKIP_COUNT DRYRUN=$DRYRUN_COUNT"
  record SUMMARY "resultado" "PASS=$PASS_COUNT FAIL=$FAIL_COUNT WARN=$WARN_COUNT SKIP=$SKIP_COUNT DRYRUN=$DRYRUN_COUNT"
  if (( rc == 0 )); then
    log INFO "RESULTADO: PASS"
  else
    log INFO "RESULTADO: FAIL"
  fi
  exit "$rc"
}

usage_common() {
  cat <<'EOF'
Opciones comunes:
  --dry-run            No ejecuta acciones destructivas ni cambios; prepara/verifica.
  --yes, -y            No pregunta confirmaciones (necesario en ejecución no interactiva).
  --quiet              Menos salida; las advertencias y fallos siguen visibles.
  --log-file ARCHIVO   Log adicional o destino (por defecto logs/phase0-<run>.log).
  --results-dir DIR    Directorio de resultados (por defecto phase0/results).
  -h, --help           Muestra esta ayuda y la de cada script.
EOF
}

# require_cmd comprueba una dependencia y la anota. Devuelve 1 si falta.
require_cmd() {
  local cmd="$1" hint="${2:-}"
  if have "$cmd"; then
    _pass "dependencia:$cmd" "encontrado: $(command -v "$cmd")"
    return 0
  fi
  _fail "dependencia:$cmd" "falta ${cmd}${hint:+ - $hint}"
  return 1
}

# confirm PROMPT [default] -> 0 si sí, 1 si no. Con --yes devuelve 0 siempre.
confirm() {
  local prompt="$1" default="${2:-n}" reply=""
  if [[ "$ASSUME_YES" == "1" ]]; then
    return 0
  fi
  if [[ ! -t 0 ]]; then
    _warn "confirmacion" "sin terminal interactiva; no se puede confirmar: $prompt"
    return 1
  fi
  local hint="[s/N]"
  if [[ "$default" == "y" || "$default" == "Y" || "$default" == "si" || "$default" == "yes" ]]; then
    hint="[S/n]"
  fi
  read -r -p "$prompt $hint " reply || true
  reply="${reply:-$default}"
  case "${reply,,}" in
    s|si|yes|y|1) return 0 ;;
    *) return 1 ;;
  esac
}

# run_cmd CMD... respeta --dry-run. No captura salida; el llamador puede redirigir.
run_cmd() {
  if [[ "$DRY_RUN" == "1" ]]; then
    log DRYRUN "ejecutaria: $*"
    return 0
  fi
  log INFO "ejecutando: $*"
  "$@"
}

# validar_mac MAC -> 0 si formato IPv4-style hexadecimal con dos puntos.
valid_mac() {
  local mac="${1,,}"
  [[ "$mac" =~ ^([0-9a-f]{2}:){5}[0-9a-f]{2}$ ]]
}

# valid_cidr CIDR -> 0 si formato IP/longitud.
valid_cidr() {
  local cidr="${1:-}"
  local ip="${cidr%/*}" len="${cidr#*/}"
  [[ "$cidr" == */* ]] || return 1
  [[ "$ip" =~ ^([0-9]{1,3}\.){3}[0-9]{1,3}$ ]] || return 1
  [[ "$len" =~ ^[0-9]{1,2}$ ]] || return 1
  (( 10#$len <= 32 )) || return 1
  local o
  IFS='.' read -r -a octets <<<"$ip"
  for o in "${octets[@]}"; do
    (( 10#$o <= 255 )) || return 1
  done
  return 0
}

# kernel_events_since EPOCH -> líneas de kernel con underrun/xrun desde epoch.
# Devuelve 0 si pudo leer el kernel, 1 si no pudo (caller decide WARN/FAIL).
kernel_underruns_since() {
  local since="$1" out=""
  if have journalctl && journalctl -k -n 1 --no-pager >/dev/null 2>&1; then
    out="$(journalctl -k --since "@$since" --no-pager 2>/dev/null | grep -iE 'underrun|xrun' | tail -n 20 || true)"
    printf '%s' "$out"
    return 0
  fi
  if have dmesg && dmesg >/dev/null 2>&1; then
    out="$(dmesg 2>/dev/null | grep -iE 'underrun|xrun' | tail -n 20 || true)"
    printf '%s' "$out"
    return 0
  fi
  return 1
}

# free_available_mb -> MB disponibles (campo available de free, fallback MemFree).
free_available_mb() {
  if have free; then
    free -m | awk '/^Mem:/ {print $7; found=1} END {if (!found) exit 1}'
  else
    awk '/^MemAvailable:/ {printf "%d\n", $2/1024; found=1} END {if (!found) {print ""; exit 1}}' /proc/meminfo
  fi
}