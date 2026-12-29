/*
 * Panel de emustream (frontend vanilla, sin build).
 *
 * Comunica con el backend Tauri vía window.__TAURI__.core.invoke. Si no hay Tauri
 * (abriendo index.html directamente) usa el mock del navegador, con los mismos
 * datos de demostración y marcado DEMO.
 */
"use strict";

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const state = {
  status: null,
  pair: null,
  games: [],
  alerts: [],
  cursor: 0,
  ui: { tab: "library", filter: "all", selectedGameId: null, alertCursor: 0 },
  pairCode: null,
  pairInstructions: "",
  loading: true,
};

const els = {
  demoBadge: $("#demo-badge"),
  demoBanner: $("#demo-banner"),
  demoBannerText: $("#demo-banner-text"),
  pairBadge: $("#pair-badge"),
  clock: $("#clock"),
  alertPill: $("#alert-pill"),
  ledPi: $("#led-pi"),
  ledLaptop: $("#led-laptop"),
  laptopState: $("#laptop-state"),
  laptopNote: $("#laptop-note"),
  libraryList: $("#library-list"),
  libraryCount: $("#library-count"),
  alertsList: $("#alerts-list"),
  alertsSubtitle: $("#alerts-subtitle"),
  controlGrid: $("#control-grid"),
  views: {
    library: $("#view-library"),
    alerts: $("#view-alerts"),
    control: $("#view-control"),
  },
  navItems: $$(".nav-item"),
  filters: $$("#filters .chip"),
  dropzone: $("#dropzone"),
  fileInput: $("#file-input"),
  addModal: $("#add-modal"),
  addForm: $("#add-form"),
  addError: $("#add-error"),
  fName: $("#f-name"),
  fSystem: $("#f-system"),
  fShort: $("#f-short"),
  fSource: $("#f-source"),
  fPath: $("#f-path"),
  fCover: $("#f-cover"),
  pairModal: $("#pair-modal"),
  pairBody: $("#pair-body"),
  toast: $("#toast"),
};

/* ------------------------------------------------------------------ utilidades */

function invoke(command, args) {
  const tauri = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
  if (typeof tauri === "function") return tauri.call(window.__TAURI__.core.invoke, command, args || {});
  if (window.DevMock && window.DevMock.invoke) return window.DevMock.invoke(command, args || {});
  return Promise.reject(new Error("No hay backend: Tauri ni el mock del navegador están disponibles."));
}

function normalizeError(error) {
  if (!error) return { code: "unknown", message: "Error desconocido." };
  if (typeof error === "string") return { code: "unknown", message: error };
  if (error.code && error.message) return { code: error.code, message: error.message, retryable: !!error.retryable };
  if (error.message) return { code: "unknown", message: error.message };
  return { code: "unknown", message: "Error desconocido." };
}

async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    const normalized = normalizeError(error);
    if (normalized.code === "not_paired") openPairing();
    throw normalized;
  }
}

let toastTimer = null;

function showToast(message, kind = "ok") {
  els.toast.textContent = message;
  els.toast.className = `toast ${kind === "error" ? "is-error" : "is-ok"}`;
  els.toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    els.toast.hidden = true;
  }, 5000);
}

function sourceLabel(source) {
  return source === "laptop" ? "Portátil" : "Raspberry";
}

function fmtDateTime(iso) {
  if (!iso) return "fecha desconocida";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString("es-ES", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function fmtTime(iso) {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

function initials(name) {
  return String(name || "?")
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((part) => part.charAt(0).toUpperCase())
    .join("");
}

function normalizeUi(ui) {
  const selected = ui && ui.selectedGameId != null ? Number(ui.selectedGameId) : null;
  return {
    tab: ["library", "alerts", "control"].includes(ui && ui.tab) ? ui.tab : "library",
    filter: ["all", "console", "laptop"].includes(ui && ui.filter) ? ui.filter : "all",
    selectedGameId: Number.isFinite(selected) && selected > 0 ? selected : null,
    alertCursor:
      ui && Number.isFinite(Number(ui.alertCursor)) ? Number(ui.alertCursor) : 0,
  };
}

/* ------------------------------------------------------------------ renderizado */

function renderTopbar() {
  const demo = !!(state.status && state.status.demo);
  els.demoBadge.hidden = !demo;
  els.demoBanner.hidden = !demo;
  if (demo && state.status) {
    els.demoBannerText.textContent =
      `DEMO: backend mock persistente (${state.status.mode}) sin SSH. ` +
      "Ajusta EMUSTREAM_PI_HOST / EMUSTREAM_MOCK para conectar la Raspberry.";
  }
  els.pairBadge.textContent = state.pair && state.pair.paired ? "Emparejado" : "No emparejado";
  els.pairBadge.title = state.pair && state.pair.paired
    ? `Emparejado${state.pair.fingerprint ? ` · ${state.pair.fingerprint}` : ""}`
    : "Abre Emparejamiento para dar órdenes a la consola.";
}

function renderSidebar() {
  const status = state.status;
  const unresolved = status ? (status.unresolvedAlerts || 0) : state.alerts.filter((a) => !a.resolved).length;

  els.alertPill.hidden = unresolved <= 0;
  els.alertPill.textContent = String(unresolved);

  const piOnline = !!(status && status.pi && status.pi.online);
  els.ledPi.classList.toggle("on", piOnline);
  els.ledPi.classList.toggle("warn", !!(status && status.pi && status.pi.throttled));

  const laptopOnline = !!(status && status.laptop && status.laptop.reachable);
  els.ledLaptop.classList.toggle("on", laptopOnline);
  els.ledLaptop.classList.toggle("off", !laptopOnline);
  els.laptopState.textContent = laptopOnline ? "en línea" : "sin respuesta";
  els.laptopNote.textContent = status && status.demo ? "DEMO" : laptopOnline ? "OK" : "sin respuesta";
}

function visibleGames() {
  const filter = state.ui.filter;
  return state.games.filter((game) => filter === "all" || game.source === filter);
}

function buildGameRow(game) {
  const row = document.createElement("div");
  row.className = "game-row"
    + (game.source === "laptop" ? " is-laptop" : "")
    + (state.ui.selectedGameId === game.id ? " is-selected" : "");
  row.setAttribute("role", "listitem");
  row.tabIndex = 0;
  row.dataset.id = String(game.id);

  const cover = document.createElement("div");
  cover.className = "cover";
  cover.textContent = initials(game.name);
  cover.title = game.cover ? `Carátula: ${game.cover}` : "Sin carátula registrada";

  const main = document.createElement("div");
  main.className = "game-main";
  const name = document.createElement("div");
  name.className = "game-name";
  name.textContent = game.name;
  const sub = document.createElement("div");
  sub.className = "game-sub";
  sub.textContent = `${game.system}${game.systemShort ? ` · ${game.systemShort}` : ""} · ${sourceLabel(game.source)}`;
  main.append(name, sub);

  const source = document.createElement("span");
  source.className = `source ${game.source}`;
  source.textContent = sourceLabel(game.source);

  const remove = document.createElement("button");
  remove.type = "button";
  remove.className = "btn";
  remove.textContent = "Quitar";
  remove.dataset.action = "remove";
  remove.dataset.id = String(game.id);

  row.append(cover, main, source, remove);

  row.addEventListener("click", () => setUi({ selectedGameId: game.id }));
  row.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      setUi({ selectedGameId: game.id });
    }
  });

  return row;
}

function renderLibrary() {
  const list = els.libraryList;
  list.textContent = "";

  if (state.loading && state.games.length === 0) {
    const loading = document.createElement("div");
    loading.className = "empty";
    loading.textContent = "Cargando biblioteca…";
    list.append(loading);
    return;
  }

  if (state.games.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = "La biblioteca está vacía. Usa «Añadir juego» o arrastra un juego.";
    list.append(empty);
  } else {
    const visible = visibleGames();
    if (visible.length === 0) {
      const empty = document.createElement("div");
      empty.className = "empty";
      empty.textContent = "No hay juegos con este filtro.";
      list.append(empty);
    } else {
      for (const game of visible) list.append(buildGameRow(game));
    }
  }

  els.libraryCount.textContent = `${visibleGames().length} de ${state.games.length} juegos`;
}

function buildAlertCard(alert) {
  const card = document.createElement("article");
  card.className = "alert-card" + (alert.resolved ? " is-resolved" : "");

  const top = document.createElement("div");
  top.className = "alert-top";
  const kicker = document.createElement("span");
  kicker.className = "alert-kicker";
  kicker.textContent = alert.resolved ? "Aviso resuelto" : "Aviso nuevo";
  top.append(kicker);
  if (alert.retryable && !alert.resolved) {
    const retry = document.createElement("span");
    retry.className = "phase-tag";
    retry.textContent = "reintentable";
    top.append(retry);
  }
  if (alert.resolved) {
    const badge = document.createElement("span");
    badge.className = "badge-resolved";
    badge.textContent = "Resuelto";
    top.append(badge);
  }
  card.append(top);

  const title = document.createElement("h2");
  title.className = "alert-title";
  title.textContent = alert.title;
  card.append(title);

  const meta = document.createElement("div");
  meta.className = "alert-meta";
  meta.textContent =
    `${fmtDateTime(alert.createdAt)} · ${alert.location || "sin ubicación"} · ` +
    `al abrir «${alert.gameName}» · pidió ayuda`;
  card.append(meta);

  if (alert.detail) {
    const detail = document.createElement("p");
    detail.className = "alert-detail";
    detail.textContent = alert.detail;
    card.append(detail);
  }

  const timeline = document.createElement("div");
  timeline.className = "timeline";
  const entries = Array.isArray(alert.timeline) ? alert.timeline : [];
  if (entries.length === 0) {
    const empty = document.createElement("div");
    empty.className = "timeline-entry";
    empty.textContent = "Sin entradas de línea de tiempo.";
    timeline.append(empty);
  } else {
    for (const entry of entries) {
      const line = document.createElement("div");
      line.className = "timeline-entry";
      const time = document.createElement("time");
      time.textContent = fmtTime(entry.at);
      const text = document.createElement("span");
      text.textContent = entry.text;
      line.append(time, text);
      timeline.append(line);
    }
  }
  card.append(timeline);

  if (!alert.resolved) {
    const actions = document.createElement("div");
    actions.className = "alert-actions";

    const wake = document.createElement("button");
    wake.type = "button";
    wake.className = "btn";
    wake.textContent = "Despertar portátil";
    wake.dataset.action = "wake";
    wake.dataset.id = String(alert.id);

    const ssh = document.createElement("button");
    ssh.type = "button";
    ssh.className = "btn";
    ssh.textContent = "Abrir terminal SSH";
    ssh.dataset.action = "ssh";
    ssh.dataset.id = String(alert.id);

    const control = document.createElement("button");
    control.type = "button";
    control.className = "btn";
    control.textContent = "Tomar el control (fase 5)";
    control.disabled = true;
    control.title = "Fase 5: el control en directo no está implementado.";

    const resolve = document.createElement("button");
    resolve.type = "button";
    resolve.className = "btn btn-primary";
    resolve.textContent = "Marcar resuelto";
    resolve.dataset.action = "resolve";
    resolve.dataset.id = String(alert.id);

    actions.append(wake, ssh, control, resolve);
    card.append(actions);
  }

  return card;
}

function renderAlerts() {
  const list = els.alertsList;
  list.textContent = "";

  const sorted = state.alerts.slice().sort((a, b) => b.id - a.id);
  els.alertsSubtitle.textContent = state.alerts.length
    ? `${sorted.filter((a) => !a.resolved).length} sin resolver · ${state.alerts.length} en total`
    : "";

  if (sorted.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = "Sin avisos. Cuando algo falle aparecerá aquí con su línea de tiempo.";
    list.append(empty);
    return;
  }

  for (const alert of sorted) list.append(buildAlertCard(alert));
}

function renderControl() {
  const grid = els.controlGrid;
  grid.textContent = "";

  const picks = state.games.slice(0, 6);
  if (picks.length === 0) {
    const empty = document.createElement("div");
    empty.className = "control-cover";
    empty.textContent = "Sin juegos";
    grid.append(empty);
    return;
  }

  for (const game of picks) {
    const cover = document.createElement("div");
    cover.className = "control-cover";
    cover.textContent = game.name;
    cover.title = `${game.system} · ${sourceLabel(game.source)}`;
    grid.append(cover);
  }
}

function applyView() {
  for (const [key, view] of Object.entries(els.views)) view.hidden = state.ui.tab !== key;
  els.navItems.forEach((item) => item.classList.toggle("is-active", item.dataset.tab === state.ui.tab));
  els.filters.forEach((chip) => chip.classList.toggle("is-active", chip.dataset.filter === state.ui.filter));
}

function renderAll() {
  renderTopbar();
  renderSidebar();
  renderLibrary();
  renderAlerts();
  renderControl();
  applyView();
}

/* ------------------------------------------------------------------ estado UI */

async function persistUi(extra) {
  const next = normalizeUi({ ...state.ui, ...(extra || {}) });
  state.ui = next;
  try {
    const saved = await invoke("cmd_ui_state_set", next);
    if (saved) state.ui = normalizeUi(saved);
  } catch (error) {
    showToast(normalizeError(error).message, "error");
  }
  return state.ui;
}

async function setUi(patch) {
  applyView();
  renderLibrary();
  await persistUi(patch);
}

/* ------------------------------------------------------------------ datos */

function mergeAlerts(incoming, cursor) {
  const byId = new Map(state.alerts.map((alert) => [alert.id, alert]));
  for (const alert of incoming || []) byId.set(alert.id, alert);
  state.alerts = Array.from(byId.values()).sort((a, b) => a.id - b.id);
}

async function refreshAll(options = {}) {
  if (options.resetAlerts) {
    state.alerts = [];
    state.ui.alertCursor = 0;
  }
  state.loading = true;
  try {
    state.ui = normalizeUi(await invoke("cmd_ui_state_get"));
    state.status = await invoke("cmd_status");
    state.pair = await invoke("cmd_pair_status");

    const [games, page] = await Promise.all([
      invoke("cmd_games_list"),
      invoke("cmd_alerts_list", { since: options.resetAlerts ? 0 : state.ui.alertCursor }),
    ]);
    state.games = Array.isArray(games) ? games : [];
    mergeAlerts(page && page.alerts ? page.alerts : [], page ? page.cursor : 0);
    if (page && typeof page.cursor === "number" && page.cursor !== state.ui.alertCursor) {
      state.ui.alertCursor = page.cursor;
      await persistUi();
    }
    renderAll();
  } catch (error) {
    const normalized = normalizeError(error);
    if (normalized.code === "not_paired") {
      state.pair = { paired: false, fingerprint: null, codeExpiresAt: null, demo: false };
      renderAll();
      openPairing();
      showToast("La consola no está emparejada. Empareja este PC para dar órdenes.", "error");
    } else {
      showToast(normalized.message, "error");
    }
  } finally {
    state.loading = false;
  }
}

async function poll() {
  if (!els.pairModal.hidden || !els.addModal.hidden) return;
  try {
    const status = await invoke("cmd_status");
    state.status = status;
    if (!state.pair || state.pair.paired !== !!(status.pairing && status.pairing.paired)) {
      state.pair = await invoke("cmd_pair_status");
    }
    const page = await invoke("cmd_alerts_list", { since: state.ui.alertCursor });
    mergeAlerts(page && page.alerts ? page.alerts : [], page ? page.cursor : 0);
    if (page && typeof page.cursor === "number" && page.cursor !== state.ui.alertCursor) {
      state.ui.alertCursor = page.cursor;
      persistUi();
    }
    renderAll();
  } catch (error) {
    // Sin red/hardware: se mantiene la última pantalla. Si era DEMO, sigue lo mismo.
  }
}

/* ------------------------------------------------------------------ añadir juego */

function showFormError(message) {
  els.addError.textContent = message;
  els.addError.hidden = false;
}

function openAddModal() {
  els.addForm.reset();
  els.addError.hidden = true;
  els.addModal.hidden = false;
  setTimeout(() => els.fName.focus(), 30);
}

function closeAddModal() {
  els.addModal.hidden = true;
}

function handleFiles(files) {
  const list = Array.from(files || []);
  if (list.length === 0) return;

  let gamePath = "";
  let cover = "";
  for (const file of list) {
    const isImage = file.type && file.type.startsWith("image/");
    // `File.path` solo existe en algunos navegadores; el nombre es el respaldo.
    const candidate = file.path || file.name || "";
    if (isImage && !cover) cover = candidate;
    else if (!isImage && !gamePath) gamePath = candidate;
  }

  if (!gamePath && !cover) {
    showToast("No se reconoció ningún archivo para añadir.", "error");
    return;
  }

  openAddModal();
  if (gamePath) els.fPath.value = gamePath;
  if (cover) els.fCover.value = cover;
  showToast(
    "Archivo arrastrado: revisa que la ruta exista en la Pi y pulsa «Añadir juego».",
    "ok"
  );
}

/* ------------------------------------------------------------------ emparejamiento */

async function openPairing() {
  els.pairModal.hidden = false;
  if (!state.pair) {
    try {
      state.pair = await invoke("cmd_pair_status");
    } catch (error) {
      state.pair = { paired: false, fingerprint: null, codeExpiresAt: null, demo: false };
    }
  }
  renderPairing();
}

function renderPairing() {
  const body = els.pairBody;
  body.textContent = "";
  const paired = !!(state.pair && state.pair.paired);

  const statusRow = document.createElement("div");
  statusRow.className = "pair-status";
  const dot = document.createElement("span");
  dot.className = "pair-dot" + (paired ? " ok" : "");
  const statusLabel = document.createElement("strong");
  statusLabel.textContent = paired ? "Emparejado" : "No emparejado";
  statusRow.append(dot, statusLabel);
  body.append(statusRow);

  if (paired) {
    const note = document.createElement("p");
    note.className = "muted";
    note.textContent =
      "La Pi guarda la clave del PC y el panel guarda el token local. " +
      "No compartas el token ni el código fuera de la sesión de emparejamiento.";
    body.append(note);

    if (state.pair.fingerprint) {
      const fingerprint = document.createElement("p");
      fingerprint.className = "pair-fingerprint";
      fingerprint.textContent = `Huella: ${state.pair.fingerprint}`;
      body.append(fingerprint);
    }
    if (state.pair.codeExpiresAt) {
      const expiry = document.createElement("p");
      expiry.className = "muted";
      expiry.textContent = `Queda código pendiente hasta ${fmtDateTime(state.pair.codeExpiresAt)}.`;
      body.append(expiry);
    }
    return;
  }

  const intro = document.createElement("p");
  intro.className = "muted";
  intro.textContent =
    "Para dar órdenes a la consola hay que emparejar este PC con la Raspberry por SSH " +
    "(clave ed25519/token).";
  body.append(intro);

  if (!state.pairCode) {
    const generate = document.createElement("button");
    generate.type = "button";
    generate.className = "btn btn-primary";
    generate.textContent = "Generar código de emparejamiento";
    generate.addEventListener("click", generatePairCode);
    body.append(generate);
    return;
  }

  const codeBox = document.createElement("div");
  codeBox.className = "pair-code";
  codeBox.textContent = state.pairCode;

  const instructions = document.createElement("p");
  instructions.className = "pair-instructions";
  instructions.textContent = state.pairInstructions || "Aprueba el código en la Raspberry (s7).";

  const label = document.createElement("label");
  label.textContent = "Código desde la Raspberry";

  const input = document.createElement("input");
  input.id = "pair-code-input";
  input.inputMode = "numeric";
  input.maxLength = 6;
  input.placeholder = "123456";

  const error = document.createElement("p");
  error.className = "form-error";
  error.hidden = true;

  const approve = document.createElement("button");
  approve.type = "button";
  approve.className = "btn btn-primary";
  approve.textContent = "Emparejar";
  approve.addEventListener("click", async () => {
    error.hidden = true;
    if (!input.value.trim()) {
      error.textContent = "Escribe el código que mostró la Raspberry.";
      error.hidden = false;
      return;
    }
    approve.disabled = true;
    try {
      state.pair = await call("cmd_pair_approve", { code: input.value.trim() });
      state.pairCode = null;
      renderPairing();
      await refreshAll();
      showToast("Emparejado con la consola.", "ok");
    } catch (err) {
      error.textContent = normalizeError(err).message;
      error.hidden = false;
    } finally {
      approve.disabled = false;
    }
  });

  body.append(codeBox, instructions, label, input, error, approve);
}

async function generatePairCode() {
  try {
    const code = await call("cmd_pair_generate");
    state.pairCode = code.code;
    state.pairInstructions = code.instructions || "";
    if (code.fingerprint) state.pair = Object.assign({}, state.pair, { fingerprint: code.fingerprint });
    renderPairing();
  } catch (error) {
    showToast(normalizeError(error).message, "error");
  }
}

/* ------------------------------------------------------------------ eventos */

function bindEvents() {
  els.navItems.forEach((item) => {
    item.addEventListener("click", () => setUi({ tab: item.dataset.tab }));
  });

  els.filters.forEach((chip) => {
    chip.addEventListener("click", () => setUi({ filter: chip.dataset.filter }));
  });

  $("#btn-add-game").addEventListener("click", openAddModal);
  $("#btn-cancel-add").addEventListener("click", closeAddModal);
  els.addForm.addEventListener("submit", async (event) => {
    event.preventDefault();
    els.addError.hidden = true;

    const payload = {
      name: els.fName.value.trim(),
      system: els.fSystem.value.trim(),
      systemShort: els.fShort.value.trim() || null,
      source: els.fSource.value,
      path: els.fPath.value.trim() || null,
      cover: els.fCover.value.trim() || null,
    };

    if (!payload.name || !payload.system) {
      showFormError("El nombre y el sistema son obligatorios.");
      return;
    }

    try {
      await call("cmd_game_add", payload);
      closeAddModal();
      await refreshAll();
      showToast(`«${payload.name}» añadido a la biblioteca.`, "ok");
    } catch (error) {
      showFormError(normalizeError(error).message);
    }
  });

  els.dropzone.addEventListener("click", () => els.fileInput.click());
  els.dropzone.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      els.fileInput.click();
    }
  });
  els.dropzone.addEventListener("dragover", (event) => {
    event.preventDefault();
    els.dropzone.classList.add("is-over");
  });
  els.dropzone.addEventListener("dragleave", () => els.dropzone.classList.remove("is-over"));
  els.dropzone.addEventListener("drop", (event) => {
    event.preventDefault();
    els.dropzone.classList.remove("is-over");
    handleFiles(event.dataTransfer ? event.dataTransfer.files : null);
  });
  els.fileInput.addEventListener("change", () => {
    handleFiles(els.fileInput.files);
    els.fileInput.value = "";
  });

  els.alertsList.addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-action]");
    if (!button) return;
    const id = Number(button.dataset.id);
    const action = button.dataset.action;
    button.disabled = true;

    try {
      if (action === "wake") {
        const result = await call("cmd_laptop_wake", {});
        showToast(result.message || "Despertar solicitado.", result.ok ? "ok" : "error");
      } else if (action === "ssh") {
        const result = await call("cmd_open_ssh_terminal", {});
        showToast(
          result.opened ? "Terminal SSH abierta." : result.note || "No se pudo abrir la terminal.",
          result.ok ? "ok" : "error"
        );
      } else if (action === "control") {
        showToast("Fase 5: el control en directo no está disponible todavía.", "error");
      } else if (action === "resolve") {
        await call("cmd_alert_resolve", { id });
        showToast("Aviso marcado como resuelto.", "ok");
      }
      await refreshAll({ resetAlerts: true });
    } catch (error) {
      showToast(normalizeError(error).message, "error");
      button.disabled = false;
    }
  });

  $("#btn-pairing").addEventListener("click", openPairing);
  $("#btn-close-pair").addEventListener("click", () => {
    els.pairModal.hidden = true;
    state.pairCode = null;
  });
  els.pairModal.addEventListener("click", (event) => {
    if (event.target === els.pairModal) {
      els.pairModal.hidden = true;
      state.pairCode = null;
    }
  });

  $("#btn-reconnect").addEventListener("click", async () => {
    try {
      state.status = await call("cmd_reconnect");
      state.pair = await invoke("cmd_pair_status");
      renderAll();
      showToast("Conexión revisada.", "ok");
    } catch (error) {
      showToast(normalizeError(error).message, "error");
    }
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      els.addModal.hidden = true;
      els.pairModal.hidden = true;
      state.pairCode = null;
    }
  });
}

/* ------------------------------------------------------------------ arranque */

function tickClock() {
  const now = new Date();
  els.clock.textContent = now.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
}

async function boot() {
  bindEvents();
  tickClock();
  setInterval(tickClock, 1000);

  await refreshAll({ resetAlerts: true });

  if (state.status && !state.status.demo) {
    // Nada que hacer: modo real con la Pi.
  } else if (state.pair && !state.pair.paired) {
    showToast("DEMO: la consola no está emparejada. Abre Emparejamiento para continuar.", "ok");
  }

  setInterval(() => {
    poll();
  }, 15000);
}

boot();