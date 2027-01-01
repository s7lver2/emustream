#!/usr/bin/env bash
# check_emulators.sh - verifica RetroArch 32/64, PCSX-ReARMed y una sesion de 15 min.
#
# No descarga ni distribuye juegos ni BIOS. Las rutas se pasan por argumentos y el
# script solo comprueba que existen y se leen. El BIOS de PS1 es del usuario.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=common.sh
source "$SCRIPT_DIR/common.sh"

SYSTEM="both"
BITS="both"
DURATION=900
INTERVAL=10
ROM=""
BIOS=""
CORE_OVERRIDE=""
RETRO_BIN_OVERRIDE=""
AUDIO_CONFIRMED=0
SPEED_CONFIRMED=0

usage() {
  cat <<EOF
check_emulators.sh - verifica emulacion N64/PS1 en Raspberry Pi OS Lite.

Uso:
  bash check_emulators.sh [opciones]

Opciones:
  --system n64|ps1|both    Sistemas a probar (por defecto: both).
  --bits 32|64|both        Bits de RetroArch (por defecto: both).
  --duration SEGUNDOS      Duracion por sesion (por defecto: 900 = 15 min).
  --interval SEGUNDOS      Intervalo de medida de temp/throttled (por defecto: 10).
  --rom RUTA               ROM del juego (obligatoria para ejecucion real).
  --bios RUTA              BIOS de PS1 (obligatorio para PS1; no se distribuye).
  --core RUTA              Core libretro concreto (opcional; se auto-detecta).
  --retro-bin RUTA         Binario de RetroArch concreto (opcional).
  --audio-confirmed        El operador ya confirma audio continuo sin cortes.
  --speed-confirmed        El operador ya confirma que se jugo a velocidad normal.
  --dry-run                No reproduce; prepara configs/comandos y verifica dependencias.
  --yes, -y                No pregunta confirmaciones.
  --help, -h               Esta ayuda.

Ejemplos:
  bash check_emulators.sh --system n64 --bits 64 --duration 900 --rom /ruta/juego.n64
  bash check_emulators.sh --system both --bits both --dry-run
  bash check_emulators.sh --system ps1 --bits 64 --rom /ruta/juego.ps1 --bios /ruta/bios.bin

Criterio de la fase 0:
  15 minutos a velocidad normal, sin cortes de audio, temperatura < 60 C y
  "vcgencmd get_throttled" = 0x0. Audio y velocidad se confirman con el operador;
  en ejecucion no interactiva se usan --audio-confirmed/--speed-confirmed.
EOF
}

while (( $# > 0 )); do
  case "$1" in
    --system)  [[ $# -ge 2 ]] || { printf 'Falta el valor de --system\n' >&2; exit 2; }; SYSTEM="$2"; shift 2 ;;
    --bits)    [[ $# -ge 2 ]] || { printf 'Falta el valor de --bits\n' >&2; exit 2; }; BITS="$2"; shift 2 ;;
    --duration) [[ $# -ge 2 ]] || { printf 'Falta el valor de --duration\n' >&2; exit 2; }; DURATION="$2"; shift 2 ;;
    --interval) [[ $# -ge 2 ]] || { printf 'Falta el valor de --interval\n' >&2; exit 2; }; INTERVAL="$2"; shift 2 ;;
    --rom)     [[ $# -ge 2 ]] || { printf 'Falta el valor de --rom\n' >&2; exit 2; }; ROM="$2"; shift 2 ;;
    --bios)    [[ $# -ge 2 ]] || { printf 'Falta el valor de --bios\n' >&2; exit 2; }; BIOS="$2"; shift 2 ;;
    --core)    [[ $# -ge 2 ]] || { printf 'Falta el valor de --core\n' >&2; exit 2; }; CORE_OVERRIDE="$2"; shift 2 ;;
    --retro-bin) [[ $# -ge 2 ]] || { printf 'Falta el valor de --retro-bin\n' >&2; exit 2; }; RETRO_BIN_OVERRIDE="$2"; shift 2 ;;
    --audio-confirmed) AUDIO_CONFIRMED=1; shift ;;
    --speed-confirmed) SPEED_CONFIRMED=1; shift ;;
    --dry-run) DRY_RUN=1; shift ;;
    --yes|-y)  ASSUME_YES=1; shift ;;
    --help|-h) usage; exit 0 ;;
    *) printf 'Opcion no reconocida: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

case "$SYSTEM" in n64|ps1|both) ;; *) printf '--system invalido: %s\n' "$SYSTEM" >&2; exit 2 ;; esac
case "$BITS" in 32|64|both) ;; *) printf '--bits invalido: %s\n' "$BITS" >&2; exit 2 ;; esac
[[ "$DURATION" =~ ^[0-9]+$ ]] && (( DURATION > 0 )) || { printf '--duration debe ser un entero positivo\n' >&2; exit 2; }
[[ "$INTERVAL" =~ ^[0-9]+$ ]] && (( INTERVAL > 0 )) || { printf '--interval debe ser un entero positivo\n' >&2; exit 2; }

init_runtime "check_emulators"
log INFO "sistema=$SYSTEM bits=$BITS duracion=${DURATION}s intervalo=${INTERVAL}s dry_run=$DRY_RUN"

OS_ID="unknown"
if [[ -r /etc/os-release ]]; then
  OS_ID="$(. /etc/os-release 2>/dev/null; printf '%s' "${ID:-unknown}")"
fi
ARCH="$(uname -m 2>/dev/null || echo desconocido)"
RAM_MB="$(awk '/^MemTotal:/ {printf "%d", $2/1024; found=1} END {if (!found) print ""}' /proc/meminfo 2>/dev/null || true)"
log INFO "SO=${OS_ID} arquitectura=${ARCH} RAM_total=${RAM_MB:-desconocida}MB"
if [[ "$ARCH" != "aarch64" && "$ARCH" != "armv7l" ]]; then
  _warn "hardware" "esto no parece una Raspberry Pi ARM (arch=$ARCH); las medidas no son validas para la pi"
fi
if [[ -n "$RAM_MB" && "$RAM_MB" -lt 900 ]]; then
  _warn "ram" "RAM total ${RAM_MB}MB: la pi debe tener 1024MB para el objetivo de 1GB"
fi

# En la Pi, PipeWire/WirePlumber suele elegir "bcm2835 Headphones" como sink por
# defecto aunque el HDMI este conectado: RetroArch sale por ALSA "default" y el
# sonido acaba en el jack, no en la tele. Avisamos para no confundirlo con un
# fallo del emulador.
check_audio_sink() {
  if (( DRY_RUN == 1 )); then return 0; fi
  if ! have wpctl; then
    _warn "audio:sink" "sin wpctl (PipeWire/WirePlumber): comprueba el audio a mano (aplay -l; speaker-test -D default -c 2 -t sine -l 1)"
    return 0
  fi
  local out sink
  out="$(XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}" wpctl status 2>/dev/null || true)"
  sink="$(awk '/Sinks:/{f=1;next} /Sink endpoints:/{f=0} f && /\*/{print; exit}' <<<"$out" | sed 's/^[^0-9]*//')"
  if grep -qi 'hdmi' <<<"$sink"; then
    _pass "audio:sink" "sink por defecto hacia HDMI: $sink"
  else
    _warn "audio:sink" "el sink por defecto no parece HDMI (${sink:-desconocido}); si juegas en la tele no se oira: export XDG_RUNTIME_DIR=/run/user/$(id -u); wpctl status; wpctl set-default <id del sink HDMI> (guia paso 08)"
  fi
}
check_audio_sink

RETRO_BIN_32=""
RETRO_BIN_64=""
COR_FOUND=""

binary_bits() {
  local bin="$1" out=""
  if have file; then
    out="$(file -L "$bin" 2>/dev/null || true)"
    if grep -qiE 'aarch64|ARM aarch64' <<<"$out"; then printf '64\n'; return 0; fi
    if grep -qiE 'ARM[, ]' <<<"$out"; then printf '32\n'; return 0; fi
  fi
  printf '\n'
}

detect_retro_bins() {
  local name path bits
  if [[ -n "$RETRO_BIN_OVERRIDE" ]]; then
    path="$RETRO_BIN_OVERRIDE"
    if [[ ! -x "$path" ]]; then
      path="$(command -v "$RETRO_BIN_OVERRIDE" 2>/dev/null || true)"
    fi
    if [[ -z "$path" || ! -x "$path" ]]; then
      _fail "retro-arch-bin" "binario no ejecutable: $RETRO_BIN_OVERRIDE"
      return 1
    fi
    bits="$(binary_bits "$path")"
    if [[ -z "$bits" ]]; then
      bits=64
      _warn "retro-arch-bits" "no se pudo inferir bits de $path; se asume 64"
    fi
    log INFO "RetroArch: $path ($bits bits)"
    if [[ "$bits" == "32" ]]; then RETRO_BIN_32="$path"; else RETRO_BIN_64="$path"; fi
    return 0
  fi

  for name in retroarch64 retroarch32 retroarch; do
    have "$name" || continue
    path="$(command -v "$name")"
    bits="$(binary_bits "$path")"
    if [[ -z "$bits" ]]; then
      bits=64
      _warn "retro-arch-bits:$name" "no se pudo inferir bits; se asume 64"
    fi
    log INFO "RetroArch encontrado: $path ($bits bits)"
    if [[ "$bits" == "32" ]]; then RETRO_BIN_32="$path"; else RETRO_BIN_64="$path"; fi
  done
  [[ -n "$RETRO_BIN_32$RETRO_BIN_64" ]]
}

find_core() {
  local pattern="$1" hit=""
  # Solo cores libretro (*_libretro.so): evita confundir el binario o los
  # plugins del mupen64plus independiente con un core de RetroArch.
  hit="$(find /opt/retropie/libretrocores /usr/lib /usr/local/lib /opt /lib \
    -type f -iname '*_libretro.so' -iname "$pattern" 2>/dev/null | head -n 1 || true)"
  printf '%s' "$hit"
}

pick_core() {
  local system="$1" hit="" p
  if [[ -n "$CORE_OVERRIDE" ]]; then
    if [[ -f "$CORE_OVERRIDE" && -r "$CORE_OVERRIDE" ]]; then
      COR_FOUND="$CORE_OVERRIDE"
      return 0
    fi
    _fail "core" "no existe o no es legible: $CORE_OVERRIDE"
    return 1
  fi
  case "$system" in
    n64)
      for p in 'mupen64plus_next*' 'mupen64plus-next*' 'mupen64plus*' 'parallel_n64*' 'parallel-n64*'; do
        hit="$(find_core "$p")"
        [[ -n "$hit" ]] && break
      done
      ;;
    ps1)
      for p in 'pcsx_rearmed*' 'pcsx-rearmed*'; do
        hit="$(find_core "$p")"
        [[ -n "$hit" ]] && break
      done
      ;;
  esac
  COR_FOUND="$hit"
  [[ -n "$hit" ]]
}

check_media() {
  local label="$1" path="$2"
  if [[ -z "$path" ]]; then
    if [[ "$DRY_RUN" == "1" ]]; then
      _dryrun "$label" "no se indico ruta (requerida para ejecucion real)"
    else
      _fail "$label" "no se indico ruta"
    fi
    return 1
  fi
  if [[ ! -e "$path" ]]; then
    if [[ "$DRY_RUN" == "1" ]]; then
      _dryrun "$label" "no existe: $path"
    else
      _fail "$label" "no existe: $path"
    fi
    return 1
  fi
  if [[ ! -f "$path" || ! -r "$path" || ! -s "$path" ]]; then
    if [[ "$DRY_RUN" == "1" ]]; then
      _dryrun "$label" "no es archivo legible y no vacio: $path"
    else
      _fail "$label" "no es archivo legible y no vacio: $path"
    fi
    return 1
  fi
  _pass "$label" "$path"
  return 0
}

make_conf() {
  local out="$1" sysdir="${2:-}"
  {
    printf '# Generado por check_emulators.sh el %s\n' "$(now_iso)"
    printf '# El core se pasa con -L en la linea de comandos; aqui solo van video/audio.\n'
    printf '# Ajusta video_driver/audio_driver si tu imagen usa KMS o PipeWire/PulseAudio.\n'
    printf 'video_fullscreen = "true"\n'
    printf 'audio_driver = "alsa"\n'
    printf 'video_driver = "gl"\n'
    if [[ -n "$sysdir" ]]; then
      # PCSX-ReARMed busca la BIOS (scph1001.bin, scph5501.bin, ...) en el
      # system_directory de RetroArch. El archivo que pasa el operador puede
      # tener otro nombre/mayusculas; se enlaza con el nombre canonico en
      # minúsculas dentro de una carpeta de la salida (sin copiar la BIOS).
      printf 'system_directory = "%s"\n' "$sysdir"
    fi
  } >"$out"
}

write_command() {
  local out="$1"
  shift
  printf '%q ' "$@" >"$out"
  printf '\n' >>"$out"
}

monitor_temps() {
  local end="$1" out="$2" interval="$3" temp throttled
  while (( $(date +%s) < end )); do
    temp=""
    throttled=""
    if have vcgencmd; then
      temp="$(vcgencmd measure_temp 2>/dev/null | sed -n 's/.*=\([0-9.]*\).*/\1/p' || true)"
      throttled="$(vcgencmd get_throttled 2>/dev/null | tr -d '\n' || true)"
    fi
    printf '%s\t%s\t%s\n' "$(date -u +%H:%M:%S)" "${temp:-NA}" "${throttled:-NA}" >>"$out"
    sleep "$interval"
  done
}

run_session() {
  local system="$1" bits="$2" bin="$3" core="$4" rom="$5" bios="${6:-}"
  local tag="${system}-${bits}"
  local conf="$RESULTS_DIR/${tag}.conf"
  local cmdfile="$RESULTS_DIR/${tag}.command"
  local elog="$RESULTS_DIR/${tag}.log"
  local samples="$RESULTS_DIR/${tag}.samples"
  local sysdir="" bname=""
  local ok=1
  local -a reasons=()
  local t0 end mon emu rc=0 elapsed max_temp="" th_nonzero=0 final_th="" underruns="" kernel_ok=0

  if [[ "$system" == "ps1" && -n "$bios" ]]; then
    sysdir="$RESULTS_DIR/bios-system-${tag}"
    bname="$(basename "$bios")"
    bname="${bname,,}"
    if (( DRY_RUN == 0 )); then
      mkdir -p "$sysdir"
      ln -sf "$(readlink -f "$bios" 2>/dev/null || printf '%s' "$bios")" "$sysdir/$bname"
    fi
    log INFO "[$tag] BIOS: $bios -> system_directory=$sysdir ($bname)"
  fi

  make_conf "$conf" "$sysdir"
  write_command "$cmdfile" "$bin" -L "$core" --appendconfig "$conf" "$rom"
  log INFO "[$tag] comando: $(tr '\n' ' ' <"$cmdfile")"

  if (( DRY_RUN == 1 )); then
    _dryrun "$tag" "comando preparado: $(tr '\n' ' ' <"$cmdfile")"
    return 0
  fi

  t0=$(date +%s)
  end=$((t0 + DURATION + 30))
  : >"$samples"
  monitor_temps "$end" "$samples" "$INTERVAL" &
  mon=$!

  log INFO "[$tag] reproduciendo por ${DURATION}s: juega a velocidad normal y verifica el audio."
  set +e
  "$bin" -L "$core" --appendconfig "$conf" "$rom" >"$elog" 2>&1 &
  emu=$!
  while kill -0 "$emu" 2>/dev/null; do
    if (( $(date +%s) - t0 >= DURATION )); then break; fi
    sleep 2
  done
  if kill -0 "$emu" 2>/dev/null; then
    kill -TERM "$emu" 2>/dev/null || true
    sleep 5
    kill -KILL "$emu" 2>/dev/null || true
  else
    wait "$emu"
    rc=$?
  fi
  kill "$mon" 2>/dev/null || true
  wait "$mon" 2>/dev/null || true
  elapsed=$(( $(date +%s) - t0 ))

  max_temp="$(awk -F'\t' '$2 ~ /^[0-9]+([.][0-9]+)?$/ {if (m=="" || $2+0 > m+0) m=$2} END {if (m=="") print ""; else print m}' "$samples")"
  th_nonzero="$(awk -F'\t' '$3 ~ /^0x[0-9a-f]+$/ && $3 != "0x0" {c++} END {print c+0}' "$samples")"
  final_th="$(awk -F'\t' 'NF>=3 {last=$3} END {print last}' "$samples")"
  if underruns="$(kernel_underruns_since "$t0")"; then
    kernel_ok=0
  else
    kernel_ok=1
  fi

  (( elapsed >= DURATION - 2 )) || { ok=0; reasons+=("sesion corta: ${elapsed}s < ${DURATION}s (rc=$rc)"); }
  if [[ -z "$max_temp" ]]; then
    ok=0
    reasons+=("no se pudo medir temperatura")
  elif awk -v t="$max_temp" 'BEGIN {exit !(t >= 60)}'; then
    ok=0
    reasons+=("temperatura maxima ${max_temp}C >= 60C")
  fi
  if (( th_nonzero > 0 )); then
    ok=0
    reasons+=("throttled distinto de 0x0 en $th_nonzero muestras (final: ${final_th:-NA})")
  fi
  if [[ -n "$underruns" ]]; then
    ok=0
    reasons+=("underrun/xrun en kernel: $(printf '%s' "$underruns" | tr '\n' ' ')")
  fi
  if (( kernel_ok != 0 )); then
    _warn "kernel:$tag" "no se pudo leer el kernel para underruns; la confirmacion de audio es la unica evidencia de cortes"
  fi

  if (( AUDIO_CONFIRMED == 0 )); then
    if confirm "¿Se oyó audio continuo durante los ${DURATION}s, sin cortes ni silencios? (s/n)" "n"; then
      AUDIO_CONFIRMED=1
    else
      ok=0
      reasons+=("audio no confirmado")
    fi
  fi
  if (( SPEED_CONFIRMED == 0 )); then
    if confirm "¿Jugaste a velocidad normal, sin slow-motion ni turbo? (s/n)" "n"; then
      SPEED_CONFIRMED=1
    else
      ok=0
      reasons+=("velocidad normal no confirmada")
    fi
  fi

  if (( ok == 1 )); then
    _pass "$tag" "${DURATION}s a velocidad normal; max=${max_temp:-?}C; throttled=${final_th:-NA}; audio OK; sin underruns detectados"
  else
    _fail "$tag" "$(printf '%s; ' "${reasons[@]}")"
    SESSION_FAIL=1
  fi
  log INFO "[$tag] log de emulacion: $elog"
  log INFO "[$tag] muestras de temperatura: $samples"
  log INFO "[$tag] config: $conf"
}

SESSION_FAIL=0

run_matrix() {
  local -a systems=() bits_list=()
  local s b bin core rom bios any_fail=0

  if [[ "$SYSTEM" == "both" ]]; then systems=(n64 ps1); else systems=("$SYSTEM"); fi
  if [[ "$BITS" == "both" ]]; then bits_list=(32 64); else bits_list=("$BITS"); fi

  for s in "${systems[@]}"; do
    for b in "${bits_list[@]}"; do
      bin=""
      if [[ "$b" == "32" ]]; then bin="$RETRO_BIN_32"; else bin="$RETRO_BIN_64"; fi
      if [[ -z "$bin" ]]; then
        _fail "prereq:${s}-${b}" "no hay binario RetroArch de ${b} bits (instala la build o usa --retro-bin)"
        any_fail=1
        continue
      fi
      if ! pick_core "$s"; then
        _fail "core:${s}" "no se encontro un core utilizable para $s"
        any_fail=1
        continue
      fi
      core="$COR_FOUND"
      rom="$ROM"
      bios=""
      if [[ "$s" == "ps1" ]]; then bios="$BIOS"; fi

      if [[ "$DRY_RUN" == "1" ]]; then
        if [[ -z "$rom" ]] || { [[ "$s" == "ps1" && -z "$bios" ]]; }; then
          _dryrun "${s}-${b}" "prerrequisitos de medio incompletos (rom/bios)"
          continue
        fi
      else
        if [[ -z "$rom" ]] || { [[ "$s" == "ps1" && -z "$bios" ]]; }; then
          _fail "medio:${s}-${b}" "falta ROM o BIOS para $s"
          any_fail=1
          continue
        fi
        if ! check_media "rom:${s}-${b}" "$rom"; then
          any_fail=1
          continue
        fi
        if [[ "$s" == "ps1" ]]; then
          if ! check_media "bios:${s}-${b}" "$bios"; then
            any_fail=1
            continue
          fi
        fi
      fi

      run_session "$s" "$b" "$bin" "$core" "$rom" "$bios"
    done
  done

  return "$(( any_fail || SESSION_FAIL ))"
}

detect_retro_bins || true
if [[ -z "$RETRO_BIN_32$RETRO_BIN_64" ]]; then
  _fail "retro-arch" "no se encontro ningun binario RetroArch (retroarch/retroarch32/retroarch64)"
fi

rc=0
run_matrix || rc=$?
if (( DRY_RUN == 1 )); then
  log INFO "Dry-run terminado: no se reprodujo ninguna sesion."
  exit 0
fi
if (( rc != 0 )); then
  log ERROR "Al menos una sesion o comprobacion fallo."
fi
finish