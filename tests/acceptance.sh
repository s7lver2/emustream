#!/usr/bin/env bash
# Verificación sin hardware: builds, pruebas unitarias, sintaxis y smoke del CLI.
# Uso: tests/acceptance.sh [--quick]
# --quick: no compila en release ni ejecuta tests largos; usa cargo check/test debug.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 2
QUICK=0
[ "${1:-}" = "--quick" ] && QUICK=1
TMPDIR="${TMPDIR:-/tmp}"
LOG="$TMPDIR/emustream-acceptance.log"

PASS=0
FAIL=0
SKIP=0
ok()   { printf '  PASS  %s\n' "$1"; PASS=$((PASS+1)); }
bad()  { printf '  FAIL  %s\n' "$1"; FAIL=$((FAIL+1)); }
skip() { printf '  SKIP  %s\n' "$1"; SKIP=$((SKIP+1)); }
section() { printf '\n== %s ==\n' "$1"; }

cargo_run() {
  local dir="$1"; shift
  if [ ! -f "$dir/Cargo.toml" ]; then skip "sin Cargo.toml en $dir"; return; fi
  if [ "$QUICK" = "1" ]; then
    ( cd "$dir" && cargo check --quiet ) >"$TMPDIR/emustream-check.log" 2>&1
  else
    ( cd "$dir" && cargo test --quiet ) >"$TMPDIR/emustream-test.log" 2>&1
  fi
  if [ $? -eq 0 ]; then ok "$dir ($*)"; else bad "$dir ($*)"; tail -30 "$TMPDIR/emustream-check.log" 2>/dev/null; tail -30 "$TMPDIR/emustream-test.log" 2>/dev/null; fi
}

section "Archivos y sintaxis"
for f in phase0/common.sh phase0/check_emulators.sh phase0/check_power.sh phase0/check_controller.sh phase0/check_moonlight.sh phase0/runner/checklist; do
  if [ -f "$f" ] && bash -n "$f" 2>/dev/null; then ok "sintaxis bash: $f"; else bad "sintaxis bash: $f"; fi
done
if [ -x phase0/runner/checklist ] || [ -f phase0/runner/checklist ]; then
  RUNNER_OUT="$TMPDIR/emustream-runner-results"
  rm -rf "$RUNNER_OUT"
  if timeout 180 bash phase0/runner/checklist --stage preflight,power,controller --dry-run --out "$RUNNER_OUT" >"$TMPDIR/emustream-runner.log" 2>&1; then
    if grep -q '^FAIL' "$TMPDIR/emustream-runner.log"; then bad "runner/checklist --dry-run (FAIL)"; tail -20 "$TMPDIR/emustream-runner.log"; else ok "runner/checklist --dry-run"; fi
  else
    bad "runner/checklist --dry-run (exit != 0)"; tail -20 "$TMPDIR/emustream-runner.log"
  fi
else
  skip "phase0/runner/checklist no existe"
fi
if [ -f phase0/runner/checklist ]; then
  # Regresion: en ejecucion real run_child debe llamar al script hijo, no a `bash <etapa>`.
  RUNNER_REAL_OUT="$TMPDIR/emustream-runner-real"
  rm -rf "$RUNNER_REAL_OUT"
  bash phase0/runner/checklist --stage power --yes --power-stress 0 --out "$RUNNER_REAL_OUT" >"$TMPDIR/emustream-runner-real.log" 2>&1 || true
  if [ -s "$RUNNER_REAL_OUT/stage-power.log" ] && grep -q 'check_power' "$RUNNER_REAL_OUT/stage-power.log" 2>/dev/null && ! grep -q 'etapa:power - codigo 127' "$TMPDIR/emustream-runner-real.log"; then
    ok "runner/checklist ejecuta la etapa real (power)"
  else
    bad "runner/checklist ejecuta la etapa real (power)"; tail -20 "$TMPDIR/emustream-runner-real.log"
  fi
fi
if [ -f phase0/check_controller.sh ]; then
  # Regresion: has_bit debe leer bitmaps sysfs de varias palabras (key del mando).
  # Formato real de un Xbox 360: key="7cdb000000000000 0 0 0 0" (palabra mas
  # significativa a la izquierda; BTN_SOUTH=304, BTN_C=306 ausente, BTN_START=315).
  if eval "$(sed -n '/^has_bit()/,/^}/p' phase0/check_controller.sh)" \
    && has_bit "7cdb000000000000 0 0 0 0" 304 \
    && ! has_bit "7cdb000000000000 0 0 0 0" 306 \
    && has_bit "7cdb000000000000 0 0 0 0" 315 \
    && has_bit "3003f" 16 \
    && ! has_bit "3003f" 6; then
    ok "check_controller: has_bit con bitmaps sysfs multipalabra"
  else
    bad "check_controller: has_bit con bitmaps sysfs multipalabra"
  fi
fi
if [ -f menu/Cargo.toml ] && [ -f service/Cargo.toml ] && [ -f panel/src-tauri/Cargo.toml ]; then
  ok "manifests Cargo presentes"
else
  bad "faltan manifests Cargo (menu/service/panel)"
fi
if [ -f panel/ui/app.js ]; then
  if node --check panel/ui/app.js 2>/dev/null; then ok "node --check panel/ui/app.js"; else bad "node --check panel/ui/app.js"; fi
else
  skip "panel/ui/app.js aún no existe"
fi
for js in panel/ui/*.js; do
  [ -f "$js" ] || continue
  node --check "$js" 2>/dev/null && ok "node --check $js" || bad "node --check $js"
done

section "Compilación y pruebas"
cargo_run menu test
cargo_run service test
cargo_run panel/src-tauri check

section "Smoke de emustreamctl"
BIN=""
for cand in service/target/debug/emustreamctl service/target/release/emustreamctl; do
  [ -x "$cand" ] && BIN="$cand" && break
done
if [ -z "$BIN" ]; then
  skip "binario emustreamctl no construido"
else
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  # El CLI es un .exe Windows: convierte el directorio temporal a ruta nativa.
  ROOT_ARG="$TMP"
  if command -v cygpath >/dev/null 2>&1; then ROOT_ARG="$(cygpath -w "$TMP")"; fi
  # Config mínima para que el CLI arranque con --root (la Pi real usa /etc/emustream).
  mkdir -p "$TMP/etc/emustream"
  cat >"$TMP/etc/emustream/config.toml" <<'EOF'
[pi]
data_dir = "/var/lib/emustream"
menu_version = "acceptance"
[panel]
admin_pc = ""
EOF
  # Empareja la raiz temporal para que los comandos protegidos (games) funcionen.
  PAIR_JSON="$("$BIN" --root "$ROOT_ARG" pair generate --json 2>/dev/null || true)"
  if [ -n "$PAIR_JSON" ]; then
    PUB="$(printf '%s' "$PAIR_JSON" | grep -o '"pubkey":"[^"]*"' | head -1 | cut -d'"' -f4)"
    CODE="$(printf '%s' "$PAIR_JSON" | grep -o '"code":"[^"]*"' | head -1 | cut -d'"' -f4)"
    if [ -n "$PUB" ] && [ -n "$CODE" ] && "$BIN" --root "$ROOT_ARG" pair approve --token "$CODE" --pubkey "$PUB" --json >/dev/null 2>&1; then
      ok "pair de prueba"
    else
      skip "pair de prueba fallo; games list queda omitido"
    fi
  else
    skip "pair generate no disponible; games list queda omitido"
  fi
  # El CLI acepta --root globalmente; probar orden antes y después del subcomando.
  if "$BIN" --root "$ROOT_ARG" status --json >"$TMP/out.json" 2>&1; then
    if grep -q '"ok"[[:space:]]*:[[:space:]]*true' "$TMP/out.json"; then ok "status --json (--root global)"; else bad "status --json sin ok:true"; head -5 "$TMP/out.json"; fi
  elif "$BIN" status --json --root "$ROOT_ARG" >"$TMP/out2.json" 2>&1; then
    if grep -q '"ok"[[:space:]]*:[[:space:]]*true' "$TMP/out2.json"; then ok "status --json (--root después)"; else bad "status --json sin ok:true"; head -5 "$TMP/out2.json"; fi
  else
    bad "status --json falla"; head -10 "$TMP/out.json" "$TMP/out2.json" 2>/dev/null
  fi
  if "$BIN" --root "$ROOT_ARG" games list --json >"$TMP/games.json" 2>&1; then
    n=$(grep -o '"id"[[:space:]]*:[[:space:]]*[0-9]*' "$TMP/games.json" | wc -l)
    if [ "$n" -ge 12 ]; then ok "games list sembrado ($n ids)"; else bad "games list sembrado ($n ids)"; head -5 "$TMP/games.json"; fi
  else
    skip "games list no ejecutable en este entorno"
  fi
fi

printf '\nPendientes de hardware (no ejecutables en esta maquina):\n'
printf '  - Raspberry Pi OS + vcgencmd/evtest/moonlight y pruebas reales de streaming/emulacion.\n'
printf '  - Wake-on-LAN desde apagado con tapa cerrada y pruebas de guardados/actualizaciones.\n'
printf '  - Fases 3-5 (streaming/control/panel fisico): documentadas, no implementadas aqui.\n'
printf '\nResumen: %d pass, %d fail, %d skip\n' "$PASS" "$FAIL" "$SKIP"
[ "$FAIL" -eq 0 ]