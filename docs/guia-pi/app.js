/* emustream · guía Pi 3B+ — interacción (sin dependencias) */
(function () {
  'use strict';

  var doc = document.documentElement;
  var live = document.getElementById('live');
  var THEME_KEY = 'emustream-guia-pi-tema';
  var DONE_KEY = 'emustream-guia-pi-hechos';
  var NET_KEY = 'emustream-guia-pi-red';
  var THEME_COLORS = { light: '#f3f0e7', dark: '#0c110e' };

  function storageGet(key, fallback) {
    try {
      var raw = localStorage.getItem(key);
      return raw === null ? fallback : raw;
    } catch (e) { return fallback; }
  }
  function storageSet(key, value) {
    try { localStorage.setItem(key, value); } catch (e) { /* modo privado */ }
  }
  function storageRemove(key) {
    try { localStorage.removeItem(key); } catch (e) {}
  }
  function announce(message) {
    if (!live) return;
    live.textContent = '';
    window.setTimeout(function () { live.textContent = message; }, 30);
  }

  /* ---------- Tema ---------- */

  var themeBtn = document.getElementById('theme-toggle');
  var metaTheme = document.getElementById('meta-theme');

  function syncTheme() {
    var dark = doc.dataset.theme === 'dark';
    if (themeBtn) {
      themeBtn.setAttribute('aria-pressed', dark ? 'true' : 'false');
      themeBtn.setAttribute('aria-label', dark ? 'Cambiar a tema claro' : 'Cambiar a tema oscuro');
    }
    if (metaTheme) metaTheme.setAttribute('content', dark ? THEME_COLORS.dark : THEME_COLORS.light);
  }
  syncTheme();
  if (themeBtn) {
    themeBtn.addEventListener('click', function () {
      var next = doc.dataset.theme === 'dark' ? 'light' : 'dark';
      doc.dataset.theme = next;
      storageSet(THEME_KEY, next);
      syncTheme();
    });
  }

  /* ---------- Progreso de pasos ---------- */

  var stepSections = Array.prototype.slice.call(document.querySelectorAll('.step[data-step]'));
  var doneButtons = Array.prototype.slice.call(document.querySelectorAll('.done-btn[data-done]'));
  var doneState = {};
  try {
    var parsed = JSON.parse(storageGet(DONE_KEY, '{}'));
    if (parsed && typeof parsed === 'object') doneState = parsed;
  } catch (e) { doneState = {}; }

  var progressLabel = document.getElementById('progress-label');
  var progressBar = document.getElementById('progress-bar');

  function renderProgress() {
    var total = stepSections.length;
    var count = 0;
    stepSections.forEach(function (section) {
      if (doneState[section.dataset.step]) count += 1;
    });
    doneButtons.forEach(function (btn) {
      var done = !!doneState[btn.dataset.done];
      btn.setAttribute('aria-pressed', done ? 'true' : 'false');
      var text = btn.querySelector('.done-text');
      if (text) text.textContent = done ? 'Hecho' : 'Marcar como hecho';
    });
    document.querySelectorAll('.rail a[href^="#paso-"]').forEach(function (link) {
      var step = link.getAttribute('href').replace('#paso-', '');
      link.classList.toggle('is-done', !!doneState[step]);
    });
    if (progressLabel) {
      progressLabel.textContent = count + '/' + total + ' pasos';
      progressLabel.setAttribute('aria-label', count + ' de ' + total + ' pasos completados');
    }
    if (progressBar) progressBar.style.width = (total ? (count / total) * 100 : 0) + '%';
  }

  doneButtons.forEach(function (btn) {
    btn.addEventListener('click', function () {
      var step = btn.dataset.done;
      if (doneState[step]) delete doneState[step];
      else doneState[step] = true;
      storageSet(DONE_KEY, JSON.stringify(doneState));
      renderProgress();
      announce(doneState[step] ? 'Paso ' + step + ' marcado como hecho' : 'Paso ' + step + ' desmarcado');
    });
  });
  renderProgress();

  /* ---------- Copiar comandos ---------- */

  function legacyCopy(text) {
    var area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.top = '0';
    area.style.left = '-9999px';
    document.body.appendChild(area);
    area.select();
    var ok = false;
    try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
    document.body.removeChild(area);
    return ok;
  }

  function copyText(text) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(text).then(
        function () { return true; },
        function () { return legacyCopy(text); }
      );
    }
    return Promise.resolve(legacyCopy(text));
  }

  document.querySelectorAll('.copy-btn').forEach(function (btn) {
    btn.addEventListener('click', function () {
      var term = btn.closest('.term');
      var code = term ? term.querySelector('pre code') : null;
      if (!code) return;
      var text = code.textContent.replace(/\s+$/, '');
      var label = btn.querySelector('.copy-label');
      var timer = null;
      copyText(text).then(function (ok) {
        btn.dataset.state = ok ? 'ok' : 'err';
        if (label) label.textContent = ok ? 'Copiado' : 'No copiado';
        announce(ok ? 'Comandos copiados al portapapeles' : 'No se pudo copiar; selecciona el texto a mano');
        if (timer) window.clearTimeout(timer);
        timer = window.setTimeout(function () {
          delete btn.dataset.state;
          if (label) label.textContent = 'Copiar';
        }, 1900);
      });
    });
  });

  /* ---------- Datos de red: sustituir valores por defecto en los comandos ---------- */

  var DEFAULTS = { piIp: '192.168.0.34', pcIp: '192.168.0.50', pcMac: 'AA:BB:CC:DD:EE:FF' };
  var FIELD_IDS = { piIp: 'var-pi-ip', pcIp: 'var-pc-ip', pcMac: 'var-pc-mac' };
  var HINT_TEXT = {
    piIp: 'IP no válida. Ejemplo: 192.168.0.34',
    pcIp: 'IP no válida. Ejemplo: 192.168.0.50',
    pcMac: 'MAC no válida. Ejemplo: AA:BB:CC:DD:EE:FF'
  };
  var values = { piIp: DEFAULTS.piIp, pcIp: DEFAULTS.pcIp, pcMac: DEFAULTS.pcMac };
  var hints = {};

  Object.keys(FIELD_IDS).forEach(function (key) {
    var input = document.getElementById(FIELD_IDS[key]);
    if (input && input.nextElementSibling) {
      hints[key] = { el: input.nextElementSibling, html: input.nextElementSibling.innerHTML };
    }
  });

  function isIpv4(text) {
    var m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(text);
    if (!m) return false;
    for (var i = 1; i < 5; i += 1) {
      var n = Number(m[i]);
      if (n > 255) return false;
    }
    return true;
  }
  function normalizeMac(text) {
    var m = /^([0-9a-fA-F]{2})[:-]([0-9a-fA-F]{2})[:-]([0-9a-fA-F]{2})[:-]([0-9a-fA-F]{2})[:-]([0-9a-fA-F]{2})[:-]([0-9a-fA-F]{2})$/.exec(text);
    if (!m) return null;
    return [m[1], m[2], m[3], m[4], m[5], m[6]].map(function (h) { return h.toUpperCase(); }).join(':');
  }
  function validateField(key, raw) {
    var text = String(raw || '').trim();
    if (key === 'pcMac') {
      var mac = normalizeMac(text);
      return mac ? { ok: true, value: mac } : { ok: false };
    }
    return isIpv4(text) ? { ok: true, value: text } : { ok: false };
  }

  function loadNetwork() {
    try {
      var saved = JSON.parse(storageGet(NET_KEY, 'null'));
      if (!saved || typeof saved !== 'object') return;
      Object.keys(values).forEach(function (key) {
        if (typeof saved[key] === 'string') {
          var checked = validateField(key, saved[key]);
          if (checked.ok) values[key] = checked.value;
        }
      });
    } catch (e) { /* ignorar almacenamiento corrupto */ }
  }

  function escapeRegExp(text) {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  }

  var tokens = Object.keys(DEFAULTS).map(function (key) { return DEFAULTS[key]; });
  var replacementRegex = new RegExp(
    tokens.sort(function (a, b) { return b.length - a.length; }).map(escapeRegExp).join('|'),
    'g'
  );
  var replacementByToken = {};
  Object.keys(DEFAULTS).forEach(function (key) { replacementByToken[DEFAULTS[key]] = key; });

  var originalText = new WeakMap();

  function applyNetwork() {
    document.querySelectorAll('.term pre code').forEach(function (code) {
      var walker = document.createTreeWalker(code, NodeFilter.SHOW_TEXT, null);
      var node;
      while ((node = walker.nextNode())) {
        if (!originalText.has(node)) originalText.set(node, node.nodeValue);
        var original = originalText.get(node);
        var next = original.replace(replacementRegex, function (match) {
          return values[replacementByToken[match]];
        });
        if (node.nodeValue !== next) node.nodeValue = next;
      }
    });
    Object.keys(FIELD_IDS).forEach(function (key) {
      var input = document.getElementById(FIELD_IDS[key]);
      if (input && document.activeElement !== input) input.value = values[key];
    });
  }

  function setHint(key, error) {
    var hint = hints[key];
    if (!hint) return;
    if (error) {
      hint.el.textContent = HINT_TEXT[key];
      hint.el.dataset.error = 'true';
    } else {
      hint.el.innerHTML = hint.html;
      delete hint.el.dataset.error;
    }
  }

  var netInputs = Object.keys(FIELD_IDS).map(function (key) {
    return { key: key, input: document.getElementById(FIELD_IDS[key]) };
  }).filter(function (item) { return item.input; });

  if (netInputs.length) {
    loadNetwork();
    netInputs.forEach(function (item) {
      item.input.value = values[item.key];

      item.input.addEventListener('input', function () {
        if (item.input.value.trim() === '') {
          item.input.removeAttribute('aria-invalid');
          setHint(item.key, false);
          values[item.key] = DEFAULTS[item.key];
          storageSet(NET_KEY, JSON.stringify(values));
          applyNetwork();
          return;
        }
        var checked = validateField(item.key, item.input.value);
        if (checked.ok) {
          item.input.removeAttribute('aria-invalid');
          setHint(item.key, false);
          values[item.key] = checked.value;
          storageSet(NET_KEY, JSON.stringify(values));
          applyNetwork();
        } else {
          item.input.setAttribute('aria-invalid', 'true');
          setHint(item.key, true);
        }
      });

      item.input.addEventListener('change', function () {
        var checked = validateField(item.key, item.input.value);
        if (checked.ok) item.input.value = checked.value;
      });

      item.input.addEventListener('blur', function () {
        if (item.input.value.trim() === '') {
          item.input.value = DEFAULTS[item.key];
          item.input.removeAttribute('aria-invalid');
          setHint(item.key, false);
          applyNetwork();
        }
      });
    });

    var resetBtn = document.getElementById('net-reset');
    if (resetBtn) {
      resetBtn.addEventListener('click', function () {
        values = { piIp: DEFAULTS.piIp, pcIp: DEFAULTS.pcIp, pcMac: DEFAULTS.pcMac };
        storageRemove(NET_KEY);
        netInputs.forEach(function (item) {
          item.input.value = values[item.key];
          item.input.removeAttribute('aria-invalid');
          setHint(item.key, false);
        });
        applyNetwork();
        announce('Datos de red restablecidos a los valores de ejemplo');
      });
    }
    applyNetwork();
  }

  /* ---------- Scroll spy del índice ---------- */

  var rail = document.querySelector('.rail');
  var topbar = document.querySelector('.topbar');
  var navLinks = Array.prototype.slice.call(document.querySelectorAll('.rail a[href^="#"]'));
  var railTargets = navLinks.map(function (link) {
    var id = link.getAttribute('href').slice(1);
    var el = document.getElementById(id);
    return el ? { id: id, el: el, links: navLinks.filter(function (l) { return l.getAttribute('href') === '#' + id; }) } : null;
  }).filter(Boolean);

  var currentId = null;
  var ticking = false;

  function updateActive() {
    ticking = false;
    if (!railTargets.length) return;
    var isChipBar = window.matchMedia('(max-width: 1080px)').matches;
    var offset = (topbar ? topbar.offsetHeight : 60) + (isChipBar && rail ? rail.offsetHeight : 0) + 48;
    var active = railTargets[0];
    for (var i = 0; i < railTargets.length; i += 1) {
      if (railTargets[i].el.getBoundingClientRect().top <= offset) active = railTargets[i];
      else break;
    }
    if (window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4) {
      active = railTargets[railTargets.length - 1];
    }
    if (active.id === currentId) return;
    currentId = active.id;
    railTargets.forEach(function (target) {
      var on = target.id === currentId;
      target.links.forEach(function (link) {
        link.classList.toggle('is-active', on);
        if (on) link.setAttribute('aria-current', 'location');
        else link.removeAttribute('aria-current');
      });
    });
    if (isChipBar && rail && active.links.length) {
      var link = active.links[0];
      var targetLeft = link.offsetLeft - rail.clientWidth / 2 + link.offsetWidth / 2;
      if (typeof rail.scrollTo === 'function') rail.scrollTo({ left: Math.max(0, targetLeft), behavior: 'smooth' });
    }
  }

  function requestUpdate() {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(updateActive);
  }

  window.addEventListener('scroll', requestUpdate, { passive: true });
  window.addEventListener('resize', requestUpdate);
  window.addEventListener('load', updateActive);
  updateActive();
})();
