/* Mock del navegador para probar la UI sin Tauri (file:// o servidor estático).
 *
 * Solo se activa si no hay API de Tauri. Persiste en localStorage
 * (`emustream.devmock.v1`) con los mismos datos de demostración que el backend
 * Rust: 12 juegos de proto/games.json, un aviso y emparejamiento inicial no
 * hecho. Nunca se usa dentro de la app Tauri.
 */
(function () {
  "use strict";

  if (window.__TAURI__) return;

  const STORAGE_KEY = "emustream.devmock.v1";
  const SEED_ALERT_ID = 1;

  function nowIso() {
    return new Date().toISOString();
  }

  function minutesAgo(minutes, seconds) {
    return new Date(Date.now() - minutes * 60000 - (seconds || 0) * 1000).toISOString();
  }

  function seedAlert() {
    return {
      id: SEED_ALERT_ID,
      created_at: minutesAgo(4, 0),
      game_id: 7,
      game_name: "Reino Abierto",
      kind: "laptop_unreachable",
      title: "No encuentro el portátil",
      detail: "El portátil no respondió al despertar al abrir «Reino Abierto».",
      location: "salón",
      timeline: [
        { at: minutesAgo(4, 8), text: "El menú intentó abrir «Reino Abierto» y el portátil no respondió." },
        { at: minutesAgo(4, 5), text: "Reintento de despertar (Wake-on-LAN) sin respuesta." },
        { at: minutesAgo(4, 2), text: "Aviso guardado en la cola y enviado al panel de administración." },
        { at: minutesAgo(4, 0), text: "s7 pidió ayuda desde el menú con Y." }
      ],
      resolved: false,
      retryable: true,
      source: "demo"
    };
  }

  function seed() {
    return {
      version: 1,
      demo: true,
      games: (window.EMUSTREAM_SEED_GAMES || []).map((g) => ({ ...g })),
      alerts: [seedAlert()],
      pairing: {
        paired: false,
        fingerprint: "SHA256:demo-fingerprint",
        code: null,
        codeExpiresAt: null
      },
      laptop_reachable: false,
      wakeAttempts: 0,
      nextGameId: 13,
      ui: { tab: "library", filter: "all", selectedGameId: null, alertCursor: 0 }
    };
  }

  function load() {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (parsed && Array.isArray(parsed.games) && Array.isArray(parsed.alerts)) return parsed;
      }
    } catch (e) {
      console.warn("mock del navegador dañado, se regenera", e);
    }
    const fresh = seed();
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(fresh));
    } catch (e) {
      console.warn("no se pudo persistir el mock del navegador", e);
    }
    return fresh;
  }

  function save(state) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch (e) {
      console.warn("no se pudo guardar el mock del navegador", e);
    }
  }

  function error(code, message) {
    const err = new Error(message);
    err.code = code;
    err.retryable = false;
    return err;
  }

  function validateGame(input) {
    const name = String(input.name || "").trim();
    const system = String(input.system || "").trim();
    if (!name) throw error("validation_error", "El nombre del juego es obligatorio.");
    if (name.length > 80) throw error("validation_error", "El nombre no puede pasar de 80 caracteres.");
    if (!system) throw error("validation_error", "El sistema es obligatorio.");
    const source = String(input.source || "").toLowerCase();
    if (source !== "console" && source !== "laptop") {
      throw error("validation_error", "Origen desconocido: usa console o laptop.");
    }
    return { name, system, source };
  }

  function status(s) {
    const unresolved = s.alerts.filter((a) => !a.resolved).length;
    return {
      ok: true,
      demo: true,
      mode: "mock",
      pi: {
        online: true,
        hostname: "pi",
        temp_c: null,
        throttled: false,
        menu_version: "1.0.0-demo"
      },
      laptop: {
        reachable: s.laptop_reachable,
        last_check_ms: null,
        note: s.laptop_reachable ? "DEMO: portátil simulado en línea" : "DEMO: sin respuesta (estado inicial de la demo)"
      },
      pairing: {
        paired: s.pairing.paired,
        fingerprint: s.pairing.fingerprint,
        codeExpiresAt: s.pairing.codeExpiresAt
          ? new Date(s.pairing.codeExpiresAt).toISOString()
          : null,
        demo: true
      },
      updates_pending: false,
      current_game: null,
      unresolvedAlerts: unresolved,
      notes: [
        "DEMO: backend mock persistente en localStorage (sin SSH).",
        "En Tauri el mock vive en panel/data/mock_state.json."
      ],
      checked_at: nowIso()
    };
  }

  function normalizeUi(ui) {
    return {
      tab: ["library", "alerts", "control"].includes(ui && ui.tab) ? ui.tab : "library",
      filter: ["all", "console", "laptop"].includes(ui && ui.filter) ? ui.filter : "all",
      selectedGameId: ui && ui.selectedGameId != null ? Number(ui.selectedGameId) : null,
      alertCursor: ui && Number.isFinite(Number(ui.alertCursor)) ? Number(ui.alertCursor) : 0
    };
  }

  async function invoke(command, args) {
    const a = args || {};
    const s = load();

    switch (command) {
      case "cmd_status":
        return status(s);

      case "cmd_games_list":
        return s.games.filter((g) => g.enabled).sort((x, y) => x.id - y.id);

      case "cmd_game_add": {
        const { name, system, source } = validateGame(a);
        const duplicate = s.games.some((g) => g.enabled && g.name.toLowerCase() === name.toLowerCase());
        if (duplicate) throw error("validation_error", `Ya hay un juego llamado «${name}» en la biblioteca.`);
        const game = {
          id: s.nextGameId,
          name,
          system,
          systemShort: a.systemShort || system.toUpperCase(),
          source,
          emulator: null,
          cover: a.cover || null,
          path: a.path || null,
          enabled: true,
          added_at: nowIso()
        };
        s.games.push(game);
        s.nextGameId += 1;
        save(s);
        return game;
      }

      case "cmd_game_remove": {
        const id = Number(a.id);
        const before = s.games.length;
        s.games = s.games.filter((g) => g.id !== id);
        if (s.games.length === before) throw error("not_found", `No hay ningún juego con id ${id}.`);
        save(s);
        return { id, removed: true };
      }

      case "cmd_alerts_list": {
        const since = Number(a.since || 0);
        const alerts = s.alerts.filter((x) => x.id > since).sort((x, y) => x.id - y.id);
        const cursor = s.alerts.reduce((max, x) => Math.max(max, x.id), since);
        return { alerts, cursor };
      }

      case "cmd_alert_resolve": {
        const id = Number(a.id);
        const alert = s.alerts.find((x) => x.id === id);
        if (!alert) throw error("not_found", `No hay ningún aviso con id ${id}.`);
        alert.resolved = true;
        alert.timeline.push({ at: nowIso(), text: "El panel marcó el aviso como resuelto." });
        save(s);
        return alert;
      }

      case "cmd_laptop_wake":
        s.wakeAttempts += 1;
        if (!s.laptop_reachable) {
          s.laptop_reachable = true;
          save(s);
          return {
            ok: true,
            attempts: s.wakeAttempts,
            latency_ms: 1800,
            message: "DEMO: despertar simulado con éxito (Wake-on-LAN/cable).",
            demo: true
          };
        }
        return {
          ok: true,
          attempts: s.wakeAttempts,
          latency_ms: 12,
          message: "El portátil ya estaba en línea (DEMO).",
          demo: true
        };

      case "cmd_open_ssh_terminal":
        return {
          ok: true,
          opened: false,
          command: "ssh emustream@pi",
          demo: true,
          note: "DEMO: no se abre ninguna terminal; en uso real se lanzaría Windows Terminal con ssh."
        };

      case "cmd_take_control":
        return {
          available: false,
          phase: 5,
          message: "El control en directo es fase 5: la vista existe y el comando está deshabilitado hasta entonces."
        };

      case "cmd_pair_status":
        return {
          paired: s.pairing.paired,
          fingerprint: s.pairing.fingerprint,
          codeExpiresAt: s.pairing.codeExpiresAt
            ? new Date(s.pairing.codeExpiresAt).toISOString()
            : null,
          demo: true
        };

      case "cmd_pair_generate": {
        const code = String(Math.floor(100000 + Math.random() * 900000));
        s.pairing.code = code;
        s.pairing.codeExpiresAt = Date.now() + 120000;
        save(s);
        return {
          code,
          fingerprint: s.pairing.fingerprint,
          expires_in_s: 120,
          instructions:
            "Pega este código en la Raspberry (s7) y aprueba el emparejamiento:\n" +
            `  emustreamctl pair approve --code ${code}\n` +
            "Vence en 120 s. No lo reenvíes por canales abiertos."
        };
      }

      case "cmd_pair_approve": {
        if (s.pairing.paired) return status(s).pairing;
        const expected = s.pairing.code || "";
        const expired = !s.pairing.codeExpiresAt || Date.now() > s.pairing.codeExpiresAt;
        if (!expected || expired || String(a.code || "").trim() !== expected) {
          throw error("validation_error", "Código inválido o caducado. Genera uno nuevo desde el panel.");
        }
        s.pairing.paired = true;
        s.pairing.code = null;
        s.pairing.codeExpiresAt = null;
        save(s);
        return status(s).pairing;
      }

      case "cmd_ui_state_get":
        return normalizeUi(s.ui);

      case "cmd_ui_state_set": {
        s.ui = normalizeUi(a);
        save(s);
        return s.ui;
      }

      case "cmd_reconnect":
        return status(s);

      default:
        throw error("not_implemented", `Comando desconocido en el mock del navegador: ${command}`);
    }
  }

  window.DevMock = { invoke };
})();