(() => {
  const STORAGE_KEY = "neuroveil_site_lang";
  const GITHUB_LATEST_API = "https://api.github.com/repos/lllPredatorlll/NeuroVeil-VPN/releases/latest";
  const I18N = window.NEUROVEIL_I18N || {
    languages: [
      { code: "ru", short: "RU", native: "Русский" },
      { code: "en", short: "EN", native: "English" }
    ],
    billingPeriods: {},
    scrollRail: {},
    pageTitles: {},
    neuralNodes: {},
    dict: {}
  };
  const SUPPORTED_LANGS = I18N.languages.map((l) => l.code);

  let currentLang = "ru";
  let activeNeuralKey = "gaming";
  let activeBillingMonths = 1;

  const billingPresets = {
    1: {
      discountPct: 0,
      ruPeriod: "за 30 дней • разовая оплата",
      enPeriod: "per 30 days • one-time payment"
    },
    3: {
      discountPct: 10,
      ruPeriod: "за 90 дней • скидка 10%",
      enPeriod: "for 90 days • save 10%"
    },
    6: {
      discountPct: 15,
      ruPeriod: "за 180 дней • скидка 15%",
      enPeriod: "for 180 days • save 15%"
    }
  };

  function formatRub(amount) {
    return `${Math.round(amount).toLocaleString("ru-RU").replace(/\u00a0/g, " ")} ₽`;
  }

  function renderPricing(months, animate = false) {
    const preset = billingPresets[months] || billingPresets[1];
    activeBillingMonths = months;

    document.querySelectorAll("[data-billing-months]").forEach((btn) => {
      const m = Number(btn.getAttribute("data-billing-months"));
      btn.classList.toggle("active", m === months);
      btn.setAttribute("aria-pressed", String(m === months));
    });

    document.querySelectorAll("[data-price-monthly]").forEach((card) => {
      const monthly = Number(card.getAttribute("data-price-monthly"));
      if (!Number.isFinite(monthly)) return;
      const full = monthly * months;
      const discounted = Math.round(full * (1 - preset.discountPct / 100));

      const valEl = card.querySelector("[data-price-value]");
      const oldEl = card.querySelector("[data-price-old]");
      const perEl = card.querySelector("[data-price-period]");

      if (valEl) {
        valEl.textContent = formatRub(discounted);
        if (animate) {
          valEl.classList.remove("price-pop");
          void valEl.offsetWidth;
          valEl.classList.add("price-pop");
        }
      }
      if (oldEl) {
        if (preset.discountPct > 0) {
          oldEl.textContent = formatRub(full);
          oldEl.style.display = "inline";
        } else {
          oldEl.textContent = "";
          oldEl.style.display = "none";
        }
      }
      if (perEl) {
        const bpMap = I18N.billingPeriods?.[months];
        perEl.textContent =
          (bpMap && bpMap[currentLang]) || (currentLang === "ru" ? preset.ruPeriod : preset.enPeriod);
      }
    });
  }

  function initPricingToggle() {
    const btns = document.querySelectorAll("[data-billing-months]");
    if (!btns.length) return;

    btns.forEach((btn) => {
      btn.addEventListener("click", () => {
        const months = Number(btn.getAttribute("data-billing-months"));
        if (billingPresets[months]) {
          renderPricing(months, true);
        }
      });
    });
  }

  const neuralNodesData = {
    gaming: {
      ru: {
        kicker: "Только нужные приложения",
        title: "Игры без роста пинга",
        metric: "+0 мс",
        desc: "Включите VPN только для браузера или Discord, а онлайн-игры, банки и локальные сервисы оставьте напрямую."
      },
      en: {
        kicker: "Only Selected Apps",
        title: "Zero Ping Penalty in Games",
        metric: "+0 ms",
        desc: "Send only your browser or Discord through the VPN while keeping online games, banking, and local services direct."
      },
      accent: "#34d399",
      border: "rgba(16, 185, 129, 0.34)",
      bg: "radial-gradient(circle at 12% 0%, rgba(16, 185, 129, 0.13), rgba(14, 17, 22, 0.84) 65%)"
    },
    protocols: {
      ru: {
        kicker: "Надёжная связь",
        title: "Работает стабильно в любой сети",
        metric: "Стабильно",
        desc: "Современное шифрование держит высокую скорость для видео, звонков и работы дома и на мобильном интернете."
      },
      en: {
        kicker: "Reliable Connection",
        title: "Stays Stable on Any Network",
        metric: "Stable",
        desc: "Modern encryption keeps speeds fast for video, calls, and everyday browsing on both Wi-Fi and mobile data."
      },
      accent: "#38bdf8",
      border: "rgba(56, 189, 248, 0.34)",
      bg: "radial-gradient(circle at 12% 0%, rgba(56, 189, 248, 0.13), rgba(14, 17, 22, 0.84) 65%)"
    },
    hotreload: {
      ru: {
        kicker: "Удобные исключения",
        title: "Настройки применяются сразу",
        metric: "0 обрывов",
        desc: "Добавляйте сайты и программы в список VPN или исключения прямо на ходу — звонки и загрузки не прерываются."
      },
      en: {
        kicker: "Effortless Exceptions",
        title: "Instant Rule Updates",
        metric: "Zero Drops",
        desc: "Add apps or websites to your VPN or bypass list on the fly without reconnecting — calls and streams stay alive."
      },
      accent: "#2dd4bf",
      border: "rgba(45, 212, 191, 0.34)",
      bg: "radial-gradient(circle at 12% 0%, rgba(45, 212, 191, 0.12), rgba(14, 17, 22, 0.84) 65%)"
    },
    privacy: {
      ru: {
        kicker: "Приватность и открытый код",
        title: "Без логов и без рекламы",
        metric: "No-Logs",
        desc: "История посещений не собирается и не передаётся. Все настройки хранятся локально, а код клиента открыт на GitHub."
      },
      en: {
        kicker: "Privacy & Open Source",
        title: "No Logs and No Ads",
        metric: "No-Logs",
        desc: "Browsing history is never collected or stored. Settings stay local on your device and the client code is open on GitHub."
      },
      accent: "#6ee7b7",
      border: "rgba(52, 211, 153, 0.32)",
      bg: "radial-gradient(circle at 12% 0%, rgba(52, 211, 153, 0.12), rgba(14, 17, 22, 0.84) 65%)"
    },
    vps: {
      ru: {
        kicker: "Полная свобода выбора",
        title: "Готовый Премиум или свой сервер",
        metric: "2 варианта",
        desc: "Пользуйтесь клиентом бесплатно со своим ключом или VPS, либо подключите готовые серверы Премиум за минуту."
      },
      en: {
        kicker: "Complete Freedom",
        title: "Ready Premium or Your Own Server",
        metric: "2 Options",
        desc: "Use the client free forever with your own key or VPS, or enable ready high-speed Premium servers in one minute."
      },
      accent: "#fbbf24",
      border: "rgba(245, 158, 11, 0.38)",
      bg: "radial-gradient(circle at 12% 0%, rgba(245, 158, 11, 0.14), rgba(16, 15, 14, 0.84) 65%)"
    },
    cross: {
      ru: {
        kicker: "Windows 10/11 • Android",
        title: "Компьютер и смартфон по QR",
        metric: "QR Sync",
        desc: "Подключайте ПК и телефон в один клик. Переносите доступ на Android мгновенным сканированием QR-кода."
      },
      en: {
        kicker: "Windows 10/11 • Android",
        title: "PC & Phone with Instant QR",
        metric: "QR Sync",
        desc: "Connect your PC and phone in one click. Transfer access to Android instantly with a built-in QR code."
      },
      accent: "#67e8f9",
      border: "rgba(6, 182, 212, 0.34)",
      bg: "radial-gradient(circle at 12% 0%, rgba(6, 182, 212, 0.12), rgba(14, 17, 22, 0.84) 65%)"
    }
  };

  function detectInitialLang() {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved && SUPPORTED_LANGS.includes(saved)) return saved;
    } catch (_) {}
    const browser = (navigator.language || "ru").toLowerCase();
    const prefix = browser.split("-")[0];
    if (prefix === "ru" || prefix === "be") return "ru";
    if (SUPPORTED_LANGS.includes(prefix)) return prefix;
    return "en";
  }

  function normalizeLookupKey(raw) {
    return String(raw || "")
      .replace(/&amp;/g, "&")
      .replace(/\s+/g, " ")
      .trim();
  }

  function applyDomTranslations(lang) {
    const dict = lang !== "ru" && lang !== "en" ? (I18N.dict?.[lang] || {}) : null;
    document.querySelectorAll('[data-lang="en"]').forEach((el) => {
      if (el.dataset.origEnHtml === undefined) {
        el.dataset.origEnHtml = el.innerHTML;
        el.dataset.origEnKeyHtml = normalizeLookupKey(el.innerHTML);
        el.dataset.origEnKeyText = normalizeLookupKey(el.textContent);
      }
      if (!dict) {
        if (el.innerHTML !== el.dataset.origEnHtml) {
          el.innerHTML = el.dataset.origEnHtml;
        }
        return;
      }
      const isPlainText = el.dataset.origEnKeyHtml === el.dataset.origEnKeyText;
      const tr =
        dict[el.dataset.origEnKeyHtml] ??
        (isPlainText ? dict[el.dataset.origEnKeyText] : undefined);
      if (typeof tr === "string" && tr.length > 0) {
        el.innerHTML = tr;
      } else if (el.innerHTML !== el.dataset.origEnHtml) {
        el.innerHTML = el.dataset.origEnHtml;
      }
    });
  }

  function renderNeuralReadout(key, animate = false) {
    const info = neuralNodesData[key];
    if (!info) return;
    activeNeuralKey = key;

    const copy = I18N.neuralNodes?.[key]?.[currentLang] || info[currentLang] || info.en || info.ru;
    const readout = document.getElementById("neuralReadout");
    const elKicker = document.getElementById("neuralKicker");
    const elTitle = document.getElementById("neuralTitle");
    const elMetric = document.getElementById("neuralMetric");
    const elDesc = document.getElementById("neuralDesc");

    if (elKicker) elKicker.textContent = copy.kicker;
    if (elTitle) elTitle.textContent = copy.title;
    if (elMetric) {
      elMetric.textContent = copy.metric;
      elMetric.style.color = info.accent;
    }
    if (elDesc) elDesc.textContent = copy.desc;

    if (readout) {
      readout.style.borderColor = info.border;
      readout.style.background = info.bg;
      if (animate) {
        readout.classList.remove("is-updating");
        void readout.offsetWidth;
        readout.classList.add("is-updating");
      }
    }

    document.querySelectorAll("[data-neural-node]").forEach((btn) => {
      btn.classList.toggle("is-active", btn.getAttribute("data-neural-node") === key);
    });
  }

  function applyLang(lang) {
    const safeLang = SUPPORTED_LANGS.includes(lang) ? lang : "ru";
    currentLang = safeLang;
    document.documentElement.lang = safeLang;
    try {
      localStorage.setItem(STORAGE_KEY, safeLang);
    } catch (_) {}

    const langObj = I18N.languages.find((l) => l.code === safeLang) || I18N.languages[0];
    document.querySelectorAll(".lang-current-code").forEach((el) => {
      el.textContent = langObj ? langObj.short : safeLang.toUpperCase();
    });
    document.querySelectorAll("[data-set-lang]").forEach((btn) => {
      const active = btn.getAttribute("data-set-lang") === safeLang;
      btn.classList.toggle("active", active);
      btn.setAttribute("aria-selected", String(active));
    });

    applyDomTranslations(safeLang);

    const page = document.body.getAttribute("data-page") || "home";
    const i18nTitles = I18N.pageTitles?.[page];
    if (i18nTitles && i18nTitles[safeLang]) {
      document.title = i18nTitles[safeLang];
    } else if (i18nTitles && i18nTitles.en) {
      document.title = i18nTitles.en;
    }

    const showcase = document.querySelector("[data-neural-showcase]");
    if (showcase) {
      const showcaseLabels = {
        ru: "Преимущества NeuroVeil VPN",
        en: "NeuroVeil VPN highlights",
        uk: "Переваги NeuroVeil VPN",
        kk: "NeuroVeil VPN артықшылықтары",
        de: "NeuroVeil VPN Vorteile",
        fr: "Avantages de NeuroVeil VPN",
        es: "Ventajas de NeuroVeil VPN",
        zh: "NeuroVeil VPN 核心优势"
      };
      showcase.setAttribute("aria-label", showcaseLabels[safeLang] || showcaseLabels.en);
    }

    renderNeuralReadout(activeNeuralKey, false);
    renderPricing(activeBillingMonths, false);
    updateScrollRailLabels();
  }

  function buildDropdownHtml() {
    const checkSvg =
      '<svg class="lang-check" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"></polyline></svg>';
    return I18N.languages
      .map(
        (l) =>
          `<button class="lang-option" type="button" role="option" aria-selected="false" data-set-lang="${l.code}"><span class="lang-option-left"><span class="lang-code-pill">${l.short}</span><span>${l.native}</span></span>${checkSvg}</button>`
      )
      .join("");
  }

  function initLangSwitch() {
    // Upgrade any legacy .lang-switch pill into the dropdown automatically
    document.querySelectorAll(".lang-switch").forEach((legacy) => {
      const wrap = document.createElement("div");
      wrap.className = "lang-dropdown";
      wrap.setAttribute("data-lang-dropdown", "");
      wrap.innerHTML = `
        <button class="lang-trigger" type="button" aria-haspopup="listbox" aria-expanded="false" aria-label="Language">
          <svg class="lang-globe" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="10"></circle>
            <line x1="2" y1="12" x2="22" y2="12"></line>
            <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"></path>
          </svg>
          <span class="lang-current-code">RU</span>
          <svg class="lang-chevron" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <polyline points="6 9 12 15 18 9"></polyline>
          </svg>
        </button>
        <div class="lang-menu" role="listbox" aria-label="Select language"></div>
      `;
      legacy.replaceWith(wrap);
    });

    const dropdowns = Array.from(document.querySelectorAll("[data-lang-dropdown]"));
    const menuHtml = buildDropdownHtml();

    function closeAllDropdowns(restoreTrigger) {
      dropdowns.forEach((dd) => {
        const wasOpen = dd.classList.contains("open");
        dd.classList.remove("open");
        const trig = dd.querySelector(".lang-trigger");
        if (trig) {
          trig.setAttribute("aria-expanded", "false");
          if (restoreTrigger && wasOpen) trig.focus();
        }
      });
    }

    dropdowns.forEach((dd, ddIdx) => {
      const menu = dd.querySelector(".lang-menu");
      const trigger = dd.querySelector(".lang-trigger");
      if (menu) {
        if (!menu.id) menu.id = `langMenu-${ddIdx + 1}`;
        menu.innerHTML = menuHtml;
        if (trigger) trigger.setAttribute("aria-controls", menu.id);
      }

      const options = () => Array.from(dd.querySelectorAll("[data-set-lang]"));

      function openDropdown(focusSelected) {
        closeAllDropdowns(false);
        dd.classList.add("open");
        if (trigger) trigger.setAttribute("aria-expanded", "true");
        if (focusSelected) {
          const opts = options();
          const activeOpt = opts.find((o) => o.classList.contains("active")) || opts[0];
          if (activeOpt) activeOpt.focus();
        }
      }

      if (trigger) {
        trigger.addEventListener("click", (e) => {
          e.stopPropagation();
          if (dd.classList.contains("open")) {
            closeAllDropdowns(false);
          } else {
            openDropdown(false);
          }
        });

        trigger.addEventListener("keydown", (e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            openDropdown(true);
          }
        });
      }

      if (menu) {
        menu.addEventListener("keydown", (e) => {
          const opts = options();
          if (!opts.length) return;
          const idx = opts.indexOf(document.activeElement);
          if (e.key === "ArrowDown") {
            e.preventDefault();
            opts[(idx + 1 + opts.length) % opts.length].focus();
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            opts[(idx - 1 + opts.length) % opts.length].focus();
          } else if (e.key === "Home") {
            e.preventDefault();
            opts[0].focus();
          } else if (e.key === "End") {
            e.preventDefault();
            opts[opts.length - 1].focus();
          } else if (e.key === "Escape") {
            e.preventDefault();
            closeAllDropdowns(true);
          }
        });
      }

      dd.addEventListener("focusout", (e) => {
        if (dd.classList.contains("open") && e.relatedTarget && !dd.contains(e.relatedTarget)) {
          closeAllDropdowns(false);
        }
      });

      options().forEach((btn) => {
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          const next = btn.getAttribute("data-set-lang");
          if (next && SUPPORTED_LANGS.includes(next)) {
            applyLang(next);
          }
          closeAllDropdowns(true);
        });
      });
    });

    document.addEventListener("click", () => closeAllDropdowns(false));
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") closeAllDropdowns(true);
    });

    applyLang(detectInitialLang());
  }

  function initMobileMenu() {
    const toggle = document.getElementById("menuToggle");
    const nav = document.getElementById("mobileNav");
    if (!toggle || !nav) return;

    function closeMobileMenu(restoreFocus) {
      if (!nav.classList.contains("open")) return;
      nav.classList.remove("open");
      toggle.setAttribute("aria-expanded", "false");
      if (restoreFocus) toggle.focus();
    }

    toggle.addEventListener("click", (e) => {
      e.stopPropagation();
      const open = nav.classList.toggle("open");
      toggle.setAttribute("aria-expanded", String(open));
    });

    nav.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", () => closeMobileMenu(false));
    });

    document.addEventListener("click", (e) => {
      if (nav.classList.contains("open") && !nav.contains(e.target) && !toggle.contains(e.target)) {
        closeMobileMenu(false);
      }
    });

    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") closeMobileMenu(true);
    });
  }

  function initHeaderScroll() {
    const header = document.querySelector(".site-header");
    if (!header) return;
    const onScroll = () => {
      header.classList.toggle("scrolled", window.scrollY > 12);
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
  }

  function initNeuralShowcase() {
    const stage = document.getElementById("neuralStage");
    const canvas = document.getElementById("neuralCanvas");
    const nodeEls = Array.from(document.querySelectorAll("[data-neural-node]"));
    if (!stage || !canvas || !nodeEls.length) return;

    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const nodeKeys = nodeEls.map((el) => el.getAttribute("data-neural-node") || "");
    const ctx = canvas.getContext("2d");

    // 6 feature nodes spaced strictly 60° apart on a tilted 3D outer orbital ring
    // so they NEVER collide with each other or overlap the central NV core
    const featureSpecs = [
      { key: nodeKeys[0] || "gaming", baseAngle: -Math.PI * 0.78 },
      { key: nodeKeys[1] || "protocols", baseAngle: -Math.PI * 0.45 },
      { key: nodeKeys[2] || "hotreload", baseAngle: -Math.PI * 0.12 },
      { key: nodeKeys[3] || "privacy", baseAngle: Math.PI * 0.22 },
      { key: nodeKeys[4] || "vps", baseAngle: Math.PI * 0.55 },
      { key: nodeKeys[5] || "cross", baseAngle: Math.PI * 0.88 }
    ];

    // Inner + outer 3D Fibonacci neural mesh vertices so the core sits INSIDE a 3D lattice
    const meshNodes = [];
    const totalMesh = 46;
    const goldenAngle = Math.PI * (3 - Math.sqrt(5));
    for (let i = 0; i < totalMesh; i++) {
      const y = 1 - (i / (totalMesh - 1)) * 2;
      const rAtY = Math.sqrt(Math.max(0, 1 - y * y));
      const theta = goldenAngle * i;
      const shell = i % 3 === 0 ? 0.62 : i % 3 === 1 ? 0.92 : 1.12;
      meshNodes.push({
        x: Math.cos(theta) * rAtY * shell,
        y: y * shell,
        z: Math.sin(theta) * rAtY * shell,
        size: i % 4 === 0 ? 2.2 : 1.4,
        phase: Math.random() * Math.PI * 2,
        emerald: i % 3 === 0
      });
    }

    // Precompute 3D edges between nearby mesh vertices
    const meshEdges = [];
    for (let i = 0; i < meshNodes.length; i++) {
      for (let j = i + 1; j < meshNodes.length; j++) {
        const a = meshNodes[i];
        const b = meshNodes[j];
        const d = Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z);
        if (d < 0.62) {
          meshEdges.push([i, j, d]);
        }
      }
    }

    let width = 0;
    let height = 0;
    let dpr = 1;
    let visible = true;
    let userInteracting = false;
    let interactionResumeTimer = 0;
    let rafId = 0;
    let autoTimer = 0;
    let nodeHalfWidths = nodeEls.map(() => 56);

    function measureNodeHalfWidths() {
      nodeHalfWidths = nodeEls.map((el) => Math.max(46, Math.ceil((el.offsetWidth || 104) * 0.5) + 6));
    }

    function pauseInteraction(autoResumeMs) {
      userInteracting = true;
      if (interactionResumeTimer) {
        window.clearTimeout(interactionResumeTimer);
        interactionResumeTimer = 0;
      }
      if (autoResumeMs > 0) {
        interactionResumeTimer = window.setTimeout(() => {
          userInteracting = false;
          interactionResumeTimer = 0;
        }, autoResumeMs);
      }
    }

    let rotY = 0.25;
    let rotX = 0.22;
    let orbitAngle = 0;
    let targetTiltX = 0;
    let targetTiltY = 0;
    let tiltX = 0;
    let tiltY = 0;
    let pulses3d = [];

    function rotate3D(x, y, z, rx, ry) {
      const cy = Math.cos(ry);
      const sy = Math.sin(ry);
      const x1 = x * cy - z * sy;
      const z1 = x * sy + z * cy;
      const cx = Math.cos(rx);
      const sx = Math.sin(rx);
      const y2 = y * cx - z1 * sx;
      const z2 = y * sx + z1 * cx;
      return { x: x1, y: y2, z: z2 };
    }

    function project3D(p, radius, cx, cy) {
      const fov = 480;
      const px = p.x * radius;
      const py = p.y * radius;
      const pz = p.z * radius;
      const perspective = fov / (fov - pz);
      return {
        x: cx + px * perspective,
        y: cy + py * perspective,
        z: pz,
        scale: perspective
      };
    }

    function getFeatureOrbitPos(spec, idx, w, h, angOffset) {
      const ang = spec.baseAngle + angOffset;
      const halfW = Math.min(nodeHalfWidths[idx] || 56, w * 0.34);
      const maxRx = Math.max(64, w * 0.5 - halfW);
      const rx = Math.min(maxRx, Math.max(82, Math.min(w * 0.35, 178)));
      const ry = Math.max(84, Math.min(h * 0.36, 126));
      const cx = w / 2;
      const cy = h / 2;
      const rawX = cx + Math.cos(ang) * rx;
      const rawY = cy + Math.sin(ang) * ry;
      const depth = Math.sin(ang); // -1 (top/back) .. +1 (bottom/front)
      return {
        x: Math.max(halfW, Math.min(w - halfW, rawX)),
        y: Math.max(36, Math.min(h - 40, rawY)),
        depth
      };
    }

    function spawnBurst(fromKey) {
      if (reduced) return;
      const idx = featureSpecs.findIndex((s) => s.key === fromKey);
      if (idx < 0) return;
      pulses3d.push({
        featureIdx: idx,
        toCore: true,
        t: 0,
        speed: 0.034,
        bright: true
      });
      for (let k = 0; k < 5; k++) {
        const m = meshNodes[Math.floor(Math.random() * meshNodes.length)];
        pulses3d.push({
          a: { x: 0, y: 0, z: 0 },
          b: { x: m.x, y: m.y, z: m.z },
          t: -0.15 - Math.random() * 0.25,
          speed: 0.026 + Math.random() * 0.012,
          bright: k < 2
        });
      }
      if (pulses3d.length > 36) pulses3d = pulses3d.slice(-36);
    }

    function activateNode(key, triggerBurst = true) {
      if (!neuralNodesData[key]) return;
      const changed = key !== activeNeuralKey;
      renderNeuralReadout(key, changed);
      if (triggerBurst) spawnBurst(key);
    }

    nodeEls.forEach((btn) => {
      const key = btn.getAttribute("data-neural-node");
      if (!key) return;
      btn.addEventListener("mouseenter", () => {
        pauseInteraction(0);
        activateNode(key, true);
      });
      btn.addEventListener("focus", () => {
        pauseInteraction(8000);
        activateNode(key, true);
      });
      btn.addEventListener("blur", () => {
        pauseInteraction(2500);
      });
      btn.addEventListener("click", () => {
        pauseInteraction(8000);
        activateNode(key, true);
      });
    });

    stage.addEventListener("mousemove", (e) => {
      const rect = stage.getBoundingClientRect();
      const nx = (e.clientX - rect.left) / Math.max(1, rect.width) - 0.5;
      const ny = (e.clientY - rect.top) / Math.max(1, rect.height) - 0.5;
      targetTiltY = nx * 0.55;
      targetTiltX = -ny * 0.42;
    });

    stage.addEventListener("mouseleave", () => {
      if (interactionResumeTimer) {
        window.clearTimeout(interactionResumeTimer);
        interactionResumeTimer = 0;
      }
      userInteracting = false;
      targetTiltX = 0;
      targetTiltY = 0;
    });

    stage.classList.add("is-orbit-active");
    renderNeuralReadout(activeNeuralKey, false);

    if (!reduced) {
      autoTimer = window.setInterval(() => {
        if (userInteracting || document.hidden || !visible) return;
        const idx = nodeKeys.indexOf(activeNeuralKey);
        const nextKey = nodeKeys[(idx + 1) % nodeKeys.length];
        if (nextKey) activateNode(nextKey, true);
      }, 4600);
    }

    if (!ctx) return;

    function resize() {
      const rect = stage.getBoundingClientRect();
      width = Math.max(260, Math.floor(rect.width));
      height = Math.max(250, Math.floor(rect.height));
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      measureNodeHalfWidths();
    }

    let frameTick = 0;
    function draw() {
      if (!visible || document.hidden) {
        rafId = 0;
        return;
      }
      frameTick += 1;
      ctx.clearRect(0, 0, width, height);

      if (!reduced) {
        rotY += userInteracting ? 0.0018 : 0.0052;
        rotX = 0.24 + Math.sin(frameTick * 0.008) * 0.14;
        if (!userInteracting) {
          orbitAngle += 0.0016;
        }
        tiltX += (targetTiltX - tiltX) * 0.07;
        tiltY += (targetTiltY - tiltY) * 0.07;
      }

      const rx = rotX + tiltX;
      const ry = rotY + tiltY;
      const cx = width / 2;
      const cy = height / 2;
      const radius = Math.min(width, height) * 0.31;

      // 1. Project inner 3D rotating neural sphere vertices
      const projMesh = meshNodes.map((m) => {
        const r = rotate3D(m.x, m.y, m.z, rx, ry);
        return { ...project3D(r, radius, cx, cy), meta: m };
      });

      // 2. Position 6 interactive feature nodes cleanly on non-overlapping 3D outer orbit (GPU-only transform)
      const projFeatures = featureSpecs.map((spec, idx) => {
        const pos = getFeatureOrbitPos(spec, idx, width, height, orbitAngle);
        const el = nodeEls[idx];
        if (el) {
          const depthNorm = (pos.depth + 1) * 0.5; // 0..1
          const nodeScale = 0.92 + depthNorm * 0.12;
          const nodeOpacity = spec.key === activeNeuralKey ? 1 : 0.78 + depthNorm * 0.22;
          const nodeZ = pos.depth >= 0 ? 8 : 6;
          el.style.setProperty("--nx-px", `${pos.x.toFixed(1)}px`);
          el.style.setProperty("--ny-px", `${pos.y.toFixed(1)}px`);
          el.style.setProperty("--nscale", nodeScale.toFixed(3));
          el.style.setProperty("--nopacity", nodeOpacity.toFixed(3));
          el.style.setProperty("--nz", String(nodeZ));
        }
        return { x: pos.x, y: pos.y - 10, key: spec.key, rawZ: pos.depth };
      });

      // 3. Draw 3D geodesic mesh edges sorted by depth
      for (let e = 0; e < meshEdges.length; e++) {
        const [i, j, dist3d] = meshEdges[e];
        const a = projMesh[i];
        const b = projMesh[j];
        const avgDepth = (a.z + b.z) / (2 * radius);
        const depthAlpha = Math.max(0.05, Math.min(0.32, (avgDepth + 1.15) * 0.14));
        const distFactor = 1 - dist3d / 0.65;
        ctx.strokeStyle =
          avgDepth > 0.2
            ? `rgba(56, 189, 248, ${(depthAlpha * distFactor).toFixed(3)})`
            : `rgba(148, 163, 184, ${(depthAlpha * 0.85 * distFactor).toFixed(3)})`;
        ctx.lineWidth = avgDepth > 0.25 ? 1.05 : 0.7;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }

      // 4. Draw subtle outer orbital ring connecting the 6 feature nodes
      for (let r = 0; r < projFeatures.length; r++) {
        const a = projFeatures[r];
        const b = projFeatures[(r + 1) % projFeatures.length];
        const isLit = a.key === activeNeuralKey || b.key === activeNeuralKey;
        ctx.strokeStyle = isLit ? "rgba(56, 189, 248, 0.34)" : "rgba(148, 163, 184, 0.13)";
        ctx.lineWidth = isLit ? 1.25 : 0.8;
        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.stroke();
      }

      // 5. Draw 3D axons from each feature node into the central core
      projFeatures.forEach((f) => {
        const isActive = f.key === activeNeuralKey;
        const depthFactor = (f.rawZ + 1) * 0.5;
        if (isActive) {
          const grad = ctx.createLinearGradient(f.x, f.y, cx, cy);
          grad.addColorStop(0, "rgba(167, 243, 208, 0.92)");
          grad.addColorStop(0.5, "rgba(16, 185, 129, 0.76)");
          grad.addColorStop(1, "rgba(56, 189, 248, 0.84)");
          ctx.strokeStyle = grad;
          ctx.lineWidth = 2.0;
        } else {
          ctx.strokeStyle = `rgba(148, 163, 184, ${(0.14 + depthFactor * 0.14).toFixed(3)})`;
          ctx.lineWidth = 0.95;
        }
        ctx.beginPath();
        ctx.moveTo(f.x, f.y);
        ctx.lineTo(cx, cy);
        ctx.stroke();
      });

      // 6. Draw 3D lattice vertices (back to front)
      const sortedMesh = [...projMesh].sort((a, b) => a.z - b.z);
      for (let i = 0; i < sortedMesh.length; i++) {
        const p = sortedMesh[i];
        const depthNorm = Math.max(0, Math.min(1, (p.z / radius + 1.15) / 2.3));
        const r = Math.max(0.9, p.meta.size * p.scale * (0.65 + depthNorm * 0.55));
        const alpha = 0.18 + depthNorm * 0.55 + 0.12 * Math.sin(frameTick * 0.04 + p.meta.phase);
        ctx.fillStyle = p.meta.emerald
          ? `rgba(52, 211, 153, ${Math.min(0.85, alpha).toFixed(2)})`
          : `rgba(186, 230, 253, ${Math.min(0.75, alpha * 0.9).toFixed(2)})`;
        ctx.beginPath();
        ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
        ctx.fill();
      }

      // 7. Ambient 3D synaptic sparks traveling between orbiting nodes, 3D sphere, and core
      if (!reduced && frameTick % 20 === 0) {
        const pickIdx = Math.floor(Math.random() * featureSpecs.length);
        pulses3d.push({
          featureIdx: pickIdx,
          toCore: Math.random() > 0.45,
          t: 0,
          speed: 0.018 + Math.random() * 0.01,
          bright: featureSpecs[pickIdx].key === activeNeuralKey
        });
      }

      const nextPulses = [];
      for (let i = 0; i < pulses3d.length; i++) {
        const p = pulses3d[i];
        p.t += p.speed;
        if (p.t >= 1) continue;
        nextPulses.push(p);
        if (p.t < 0) continue;

        let sx = cx;
        let sy = cy;
        let pScale = 1;
        if (typeof p.featureIdx === "number" && projFeatures[p.featureIdx]) {
          const f = projFeatures[p.featureIdx];
          const tVal = p.toCore ? p.t : 1 - p.t;
          sx = f.x + (cx - f.x) * tVal;
          sy = f.y + (cy - f.y) * tVal;
          pScale = 0.95 + (1 - tVal) * 0.15;
        } else if (p.a && p.b) {
          const ix = p.a.x + (p.b.x - p.a.x) * p.t;
          const iy = p.a.y + (p.b.y - p.a.y) * p.t;
          const iz = p.a.z + (p.b.z - p.a.z) * p.t;
          const rot = rotate3D(ix, iy, iz, rx, ry);
          const proj = project3D(rot, radius, cx, cy);
          sx = proj.x;
          sy = proj.y;
          pScale = proj.scale;
        }
        const rad = (p.bright ? 4.0 : 2.6) * pScale;
        const halo = ctx.createRadialGradient(sx, sy, 0, sx, sy, rad * 3);
        halo.addColorStop(0, p.bright ? "rgba(236, 253, 245, 0.96)" : "rgba(186, 230, 253, 0.85)");
        halo.addColorStop(0.38, p.bright ? "rgba(16, 185, 129, 0.72)" : "rgba(56, 189, 248, 0.48)");
        halo.addColorStop(1, "rgba(16, 185, 129, 0)");
        ctx.fillStyle = halo;
        ctx.beginPath();
        ctx.arc(sx, sy, rad * 3, 0, Math.PI * 2);
        ctx.fill();
      }
      pulses3d = nextPulses;

      if (!reduced) {
        rafId = window.requestAnimationFrame(draw);
      }
    }

    function startLoop() {
      if (reduced) {
        draw();
        return;
      }
      if (!rafId && visible && !document.hidden) {
        rafId = window.requestAnimationFrame(draw);
      }
    }

    resize();
    startLoop();
    spawnBurst(activeNeuralKey);

    let resizeTimer = 0;
    window.addEventListener("resize", () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        resize();
        if (reduced) draw();
      }, 140);
    });

    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) startLoop();
    });

    if (typeof IntersectionObserver !== "undefined") {
      const obs = new IntersectionObserver(
        (entries) => {
          visible = Boolean(entries[0]?.isIntersecting);
          if (visible) startLoop();
        },
        { threshold: 0.05 }
      );
      obs.observe(stage);
    }

    window.addEventListener("beforeunload", () => {
      if (autoTimer) window.clearInterval(autoTimer);
    });
  }

  function init3DNeuralWorld() {
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return;
    }
    const canvas = document.getElementById("neuralWorldCanvas");
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = 0;
    let height = 0;
    let dpr = 1;
    let nodes = [];
    let pulses = [];
    let rafId = 0;
    let targetYaw = 0;
    let targetPitch = 0;
    let yaw = 0;
    let pitch = 0;
    let lastScrollY = window.scrollY || 0;
    let scrollVelocity = 0;

    const Z_MIN = 70;
    const Z_MAX = 1350;
    const FOV = 440;

    function spawnNode(randomZ) {
      // Distribute in a wide 3D tunnel around the viewer so nodes surround the camera
      const angle = Math.random() * Math.PI * 2;
      const spread = 160 + Math.random() * 820;
      return {
        x: Math.cos(angle) * spread * 1.25,
        y: Math.sin(angle) * spread * 0.78,
        z: randomZ ? Z_MIN + Math.random() * (Z_MAX - Z_MIN) : Z_MAX - Math.random() * 120,
        r: 1.4 + Math.random() * 1.8,
        kind: Math.random() < 0.34 ? "emerald" : Math.random() < 0.68 ? "cyan" : "silver"
      };
    }

    function resize() {
      width = Math.max(320, window.innerWidth);
      height = Math.max(320, window.innerHeight);
      dpr = width < 720 ? 1 : Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const targetCount = width < 720 ? 36 : 88;
      if (nodes.length !== targetCount) {
        nodes = Array.from({ length: targetCount }, () => spawnNode(true));
      }
    }

    let tick = 0;
    let lastFrameAt = 0;
    function step(now) {
      if (document.hidden) {
        rafId = 0;
        return;
      }
      if (width < 720 && now - lastFrameAt < 32) {
        rafId = window.requestAnimationFrame(step);
        return;
      }
      lastFrameAt = now;
      tick += 1;
      ctx.clearRect(0, 0, width, height);

      yaw += (targetYaw - yaw) * 0.045;
      pitch += (targetPitch - pitch) * 0.045;
      scrollVelocity *= 0.9;

      const forwardSpeed = 0.72 + Math.max(-9, Math.min(12, scrollVelocity * 0.24));
      const cx = width / 2;
      const cy = height / 2;
      const cosY = Math.cos(yaw);
      const sinY = Math.sin(yaw);
      const cosP = Math.cos(pitch);
      const sinP = Math.sin(pitch);

      const projected = new Array(nodes.length);
      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i];
        n.z -= forwardSpeed;
        if (n.z < Z_MIN) {
          nodes[i] = spawnNode(false);
        } else if (n.z > Z_MAX + 40) {
          n.z = Z_MIN + 20;
        }
        const cur = nodes[i];

        // Rotate world slightly around camera for true 3D "inside the mesh" look-around
        const rx = cur.x * cosY - (cur.z - 420) * sinY;
        const rz1 = cur.x * sinY + (cur.z - 420) * cosY + 420;
        const ry = cur.y * cosP - (rz1 - 420) * sinP;
        const rz = cur.y * sinP + (rz1 - 420) * cosP + 420;

        if (rz <= 25) {
          projected[i] = null;
          continue;
        }
        const s = FOV / rz;
        const sx = cx + rx * s;
        const sy = cy + ry * s;
        // Fade gracefully at far fog and very close to the lens
        const farFade = Math.max(0, Math.min(1, (Z_MAX - cur.z) / 360));
        const nearFade = Math.max(0, Math.min(1, (cur.z - Z_MIN) / 140));
        const alpha = farFade * nearFade;
        projected[i] = { sx, sy, s, alpha, x: cur.x, y: cur.y, z: cur.z, r: cur.r, kind: cur.kind };
      }

      // 3D lattice connections between nearby nodes
      const maxDist3D = width < 720 ? 270 : 320;
      const maxDistSq = maxDist3D * maxDist3D;
      for (let i = 0; i < projected.length; i++) {
        const a = projected[i];
        if (!a || a.alpha <= 0.02) continue;
        if (a.sx < -140 || a.sx > width + 140 || a.sy < -140 || a.sy > height + 140) continue;

        for (let j = i + 1; j < projected.length; j++) {
          const b = projected[j];
          if (!b || b.alpha <= 0.02) continue;
          const dx = a.x - b.x;
          const dy = a.y - b.y;
          const dz = a.z - b.z;
          const dSq = dx * dx + dy * dy + dz * dz;
          if (dSq < maxDistSq) {
            const prox = 1 - Math.sqrt(dSq) / maxDist3D;
            const lineAlpha = prox * Math.min(a.alpha, b.alpha) * 0.22;
            if (lineAlpha < 0.01) continue;
            const isVeilEdge = a.kind === "emerald" && b.kind === "emerald";
            ctx.strokeStyle = isVeilEdge
              ? `rgba(16, 185, 129, ${(lineAlpha * 1.15).toFixed(3)})`
              : `rgba(148, 163, 184, ${lineAlpha.toFixed(3)})`;
            ctx.lineWidth = Math.max(0.55, Math.min(1.6, ((a.s + b.s) * 0.5) * 0.85));
            ctx.beginPath();
            ctx.moveTo(a.sx, a.sy);
            ctx.lineTo(b.sx, b.sy);
            ctx.stroke();

            if (tick % 38 === 0 && pulses.length < 14 && Math.random() < 0.03) {
              pulses.push({ i, j, t: 0, speed: 0.022 + Math.random() * 0.016, emerald: isVeilEdge || Math.random() < 0.5 });
            }
          }
        }
      }

      // Traveling 3D synaptic sparks inside the tunnel
      const nextPulses = [];
      for (let k = 0; k < pulses.length; k++) {
        const p = pulses[k];
        p.t += p.speed;
        const a = projected[p.i];
        const b = projected[p.j];
        if (p.t >= 1 || !a || !b) continue;
        nextPulses.push(p);
        const px = a.sx + (b.sx - a.sx) * p.t;
        const py = a.sy + (b.sy - a.sy) * p.t;
        const rad = Math.max(1.8, ((a.s + b.s) * 0.5) * 3.4);
        const g = ctx.createRadialGradient(px, py, 0, px, py, rad * 2.8);
        g.addColorStop(0, p.emerald ? "rgba(167, 243, 208, 0.9)" : "rgba(186, 230, 253, 0.85)");
        g.addColorStop(0.45, p.emerald ? "rgba(16, 185, 129, 0.45)" : "rgba(56, 189, 248, 0.38)");
        g.addColorStop(1, "rgba(16, 185, 129, 0)");
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.arc(px, py, rad * 2.8, 0, Math.PI * 2);
        ctx.fill();
      }
      pulses = nextPulses;

      // Render 3D nodes
      for (let i = 0; i < projected.length; i++) {
        const p = projected[i];
        if (!p || p.alpha <= 0.02) continue;
        if (p.sx < -40 || p.sx > width + 40 || p.sy < -40 || p.sy > height + 40) continue;
        const rad = Math.max(0.8, Math.min(4.6, p.r * p.s * 1.1));
        ctx.fillStyle =
          p.kind === "emerald"
            ? `rgba(52, 211, 153, ${(p.alpha * 0.62).toFixed(3)})`
            : p.kind === "cyan"
              ? `rgba(125, 211, 252, ${(p.alpha * 0.54).toFixed(3)})`
              : `rgba(203, 213, 225, ${(p.alpha * 0.42).toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(p.sx, p.sy, rad, 0, Math.PI * 2);
        ctx.fill();
      }

      rafId = window.requestAnimationFrame(step);
    }

    function startLoop() {
      if (!rafId && !document.hidden) {
        rafId = window.requestAnimationFrame(step);
      }
    }

    resize();
    startLoop();

    let resizeTimer = 0;
    window.addEventListener("resize", () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resize, 150);
    });

    window.addEventListener("mousemove", (e) => {
      const nx = e.clientX / Math.max(1, width) - 0.5;
      const ny = e.clientY / Math.max(1, height) - 0.5;
      targetYaw = nx * 0.16;
      targetPitch = -ny * 0.12;
    }, { passive: true });

    window.addEventListener("scroll", () => {
      const curY = window.scrollY || 0;
      const delta = curY - lastScrollY;
      lastScrollY = curY;
      scrollVelocity = Math.max(-36, Math.min(42, scrollVelocity + delta * 0.35));
    }, { passive: true });

    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) startLoop();
    });
  }

  function initHeroCanvas() {
    if (document.getElementById("neuralWorldCanvas")) return;
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      return;
    }
    const host = document.querySelector(".hero") || document.querySelector(".doc-hero");
    if (!host) return;

    const canvas = document.createElement("canvas");
    canvas.className = "hero-canvas";
    canvas.setAttribute("aria-hidden", "true");
    host.insertBefore(canvas, host.firstChild);

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const isCompact = host.classList.contains("doc-hero");
    const isPremiumPage = (document.body.getAttribute("data-page") || "") === "premium";
    const lineRgb = isPremiumPage ? "245, 185, 66" : "148, 163, 184";
    const warmRgb = isPremiumPage ? "251, 191, 36" : "52, 211, 153";
    const coolRgb = isPremiumPage ? "254, 243, 199" : "125, 211, 252";
    let width = 0;
    let height = 0;
    let dpr = 1;
    let particles = [];
    let rafId = 0;
    let visible = true;
    const mouse = { x: -9999, y: -9999, active: false };

    function resize() {
      const rect = host.getBoundingClientRect();
      width = Math.max(320, Math.floor(rect.width));
      height = Math.max(220, Math.floor(rect.height));
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      const targetCount = Math.min(
        isCompact ? 34 : 58,
        Math.max(18, Math.floor((width * height) / (isCompact ? 16000 : 14500)))
      );
      particles = Array.from({ length: targetCount }, () => ({
        x: Math.random() * width,
        y: Math.random() * height,
        vx: (Math.random() - 0.5) * 0.34,
        vy: (Math.random() - 0.5) * 0.28,
        r: 1.1 + Math.random() * 1.9,
        alpha: 0.28 + Math.random() * 0.52,
        warm: Math.random() > 0.35
      }));
    }

    function step() {
      if (!visible || document.hidden) {
        rafId = 0;
        return;
      }
      ctx.clearRect(0, 0, width, height);

      const maxDist = isCompact ? 115 : 140;
      for (let i = 0; i < particles.length; i++) {
        const p = particles[i];
        if (mouse.active) {
          const dx = mouse.x - p.x;
          const dy = mouse.y - p.y;
          const distSq = dx * dx + dy * dy;
          if (distSq < 26000 && distSq > 4) {
            const force = (1 - Math.sqrt(distSq) / 162) * 0.018;
            p.vx += (dx / Math.sqrt(distSq)) * force;
            p.vy += (dy / Math.sqrt(distSq)) * force;
          }
        }

        p.vx *= 0.992;
        p.vy *= 0.992;
        const speed = Math.hypot(p.vx, p.vy);
        if (speed < 0.08) {
          p.vx += (Math.random() - 0.5) * 0.04;
          p.vy += (Math.random() - 0.5) * 0.04;
        } else if (speed > 0.75) {
          p.vx = (p.vx / speed) * 0.75;
          p.vy = (p.vy / speed) * 0.75;
        }

        p.x += p.vx;
        p.y += p.vy;

        if (p.x < -10) p.x = width + 10;
        if (p.x > width + 10) p.x = -10;
        if (p.y < -10) p.y = height + 10;
        if (p.y > height + 10) p.y = -10;

        for (let j = i + 1; j < particles.length; j++) {
          const q = particles[j];
          const dx = p.x - q.x;
          const dy = p.y - q.y;
          const d = Math.hypot(dx, dy);
          if (d < maxDist) {
            const lineAlpha = (1 - d / maxDist) * 0.16;
            ctx.strokeStyle = `rgba(${lineRgb}, ${lineAlpha.toFixed(3)})`;
            ctx.lineWidth = 0.85;
            ctx.beginPath();
            ctx.moveTo(p.x, p.y);
            ctx.lineTo(q.x, q.y);
            ctx.stroke();
          }
        }

        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = p.warm
          ? `rgba(${warmRgb}, ${p.alpha.toFixed(2)})`
          : `rgba(${coolRgb}, ${(p.alpha * 0.85).toFixed(2)})`;
        ctx.fill();
      }

      rafId = window.requestAnimationFrame(step);
    }

    function startLoop() {
      if (!rafId && visible && !document.hidden) {
        rafId = window.requestAnimationFrame(step);
      }
    }

    resize();
    startLoop();

    let resizeTimer = 0;
    window.addEventListener("resize", () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(resize, 160);
    });

    host.addEventListener("mousemove", (e) => {
      const rect = host.getBoundingClientRect();
      mouse.x = e.clientX - rect.left;
      mouse.y = e.clientY - rect.top;
      mouse.active = true;
    });

    host.addEventListener("mouseleave", () => {
      mouse.active = false;
    });

    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) startLoop();
    });

    if (typeof IntersectionObserver !== "undefined") {
      const obs = new IntersectionObserver(
        (entries) => {
          visible = Boolean(entries[0]?.isIntersecting);
          if (visible) startLoop();
        },
        { threshold: 0.02 }
      );
      obs.observe(host);
    }
  }

  function initInteractiveCards() {
    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const finePointer =
      window.matchMedia && window.matchMedia("(hover: hover) and (pointer: fine)").matches;

    const cardSelector =
      ".card, .price-card, .metric-card, .hub-card, .step-card, .benefit-item, .dl-card, .choice-card, .faq-card";
    const cards = document.querySelectorAll(cardSelector);

    cards.forEach((el) => {
      el.classList.add("nv-spotlight");
      if (!finePointer || reduced) return;

      const noTilt =
        el.classList.contains("choice-card") ||
        el.classList.contains("price-card") ||
        el.classList.contains("dl-card");

      el.addEventListener("mousemove", (e) => {
        const rect = el.getBoundingClientRect();
        const x = e.clientX - rect.left;
        const y = e.clientY - rect.top;
        el.style.setProperty("--mx", `${x.toFixed(1)}px`);
        el.style.setProperty("--my", `${y.toFixed(1)}px`);

        if (!noTilt) {
          const rx = ((y / rect.height) - 0.5) * -3.6;
          const ry = ((x / rect.width) - 0.5) * 3.6;
          el.style.transform = `perspective(900px) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg)`;
        }
      });

      el.addEventListener("mouseleave", () => {
        if (!noTilt) {
          el.style.transform = "";
        }
      });
    });
  }

  const scrollRailLabels = {
    top: { ru: "Главная", en: "Top" },
    features: { ru: "Преимущества", en: "Why Us" },
    choices: { ru: "Бесплатно / Премиум", en: "Free / Premium" },
    "how-it-works": { ru: "Как начать", en: "How It Works" },
    download: { ru: "Скачать", en: "Download" }
  };

  function getScrollRailLabel(id) {
    const dict = I18N.scrollRail?.[id] || scrollRailLabels[id];
    if (!dict) return id;
    return dict[currentLang] || dict.en || dict.ru || id;
  }

  function updateScrollRailLabels() {
    document.querySelectorAll("[data-rail-target]").forEach((btn) => {
      const id = btn.getAttribute("data-rail-target") || "top";
      const labelEl = btn.querySelector(".scroll-rail-label");
      const text = getScrollRailLabel(id);
      if (labelEl) labelEl.textContent = text;
      btn.setAttribute("aria-label", text);
    });
  }

  function initScrollExperience() {
    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const isHome = (document.body.getAttribute("data-page") || "") === "home";
    const scenes = isHome ? Array.from(document.querySelectorAll(".home-scene")) : [];

    // 1. Top reading progress bar
    const progressWrap = document.createElement("div");
    progressWrap.className = "scroll-progress";
    progressWrap.setAttribute("aria-hidden", "true");
    const progressBar = document.createElement("div");
    progressBar.className = "scroll-progress-bar";
    progressWrap.appendChild(progressBar);
    document.body.appendChild(progressWrap);

    // 2. Right-side interactive section navigation rail on homepage
    const railSections = [];

    function scrollToScene(idx) {
      const clamped = Math.max(0, Math.min(scenes.length - 1, idx));
      const target = scenes[clamped];
      if (!target) return;
      const scrollBehavior = reduced ? "auto" : "smooth";
      if (clamped === 0) {
        window.scrollTo({ top: 0, behavior: scrollBehavior });
      } else {
        target.scrollIntoView({ behavior: scrollBehavior, block: "start" });
      }
    }

    if (isHome && scenes.length >= 2) {
      const rail = document.createElement("nav");
      rail.className = "scroll-rail";
      rail.setAttribute("aria-label", "Section navigation");

      scenes.forEach((el, idx) => {
        const id = el.id || `scene-${idx}`;
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = idx === 0 ? "scroll-rail-btn is-active" : "scroll-rail-btn";
        btn.setAttribute("data-rail-target", id);
        const dict = scrollRailLabels[id] || { ru: id, en: id };
        btn.setAttribute("aria-label", dict.ru);
        btn.innerHTML = `<span class="scroll-rail-label">${dict[currentLang] || dict.ru}</span><span class="scroll-rail-dot"></span>`;
        btn.addEventListener("click", () => scrollToScene(idx));
        rail.appendChild(btn);
        railSections.push({ id, el, btn });
      });
      document.body.appendChild(rail);
    }

    updateScrollRailLabels();

    // 3. Band divider reveal for non-scene pages
    const bands = document.querySelectorAll("section.band:not(.home-scene)");
    if (bands.length && typeof IntersectionObserver !== "undefined" && !reduced) {
      const bandObs = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (entry.isIntersecting) {
              entry.target.classList.add("band-visible");
              bandObs.unobserve(entry.target);
            }
          });
        },
        { threshold: 0.06, rootMargin: "0px 0px -40px 0px" }
      );
      bands.forEach((b) => bandObs.observe(b));
    } else {
      bands.forEach((b) => b.classList.add("band-visible"));
    }

    // 4. Smooth RAF scroll handler: progress bar, aura parallax & portioned scene cross-fade
    let ticking = false;
    function updateOnScroll() {
      ticking = false;
      const y = window.scrollY || window.pageYOffset || 0;
      const vh = window.innerHeight || 800;
      const docHeight = Math.max(1, document.documentElement.scrollHeight - vh);
      const pct = Math.max(0, Math.min(1, y / docHeight));
      progressBar.style.transform = `scaleX(${pct.toFixed(4)})`;

      const desktopPortioned =
        isHome && scenes.length >= 2 && !reduced && window.innerWidth >= 960 && vh >= 640;

      if (!reduced) {
        const auraShift = Math.min(180, y * 0.14);
        document.body.style.setProperty("--aura-shift", `${auraShift.toFixed(1)}px`);
      }

      if (scenes.length) {
        const headerH = 72;
        const usableH = Math.max(200, vh - headerH);
        const vpCenter = headerH + usableH * 0.5;
        let bestIdx = 0;
        let bestVisible = -1;

        for (let i = 0; i < scenes.length; i++) {
          const sec = scenes[i];
          const inner = sec.querySelector(".scene-inner");
          const rect = sec.getBoundingClientRect();
          const visTop = Math.max(rect.top, headerH);
          const visBottom = Math.min(rect.bottom, vh);
          const visH = Math.max(0, visBottom - visTop);
          const visRatio = Math.min(1, visH / Math.min(usableH, Math.max(1, rect.height)));

          if (visH > bestVisible) {
            bestVisible = visH;
            bestIdx = i;
          }

          if (inner) {
            if (desktopPortioned) {
              // Smooth zoom & fade as sections enter/leave viewport (no blur, compact spacing)
              let fadeProgress = 0;
              if (i === 0 && y < 48) {
                fadeProgress = 0;
              } else if (i === scenes.length - 1 && y >= docHeight - 36) {
                fadeProgress = 0;
              } else {
                const t = Math.max(0, Math.min(1, (0.78 - visRatio) / 0.72));
                fadeProgress = t * t * (3 - 2 * t);
              }

              const secCenter = rect.top + rect.height * 0.5;
              const dir = secCenter < vpCenter ? -1 : 1;
              const opacity = Math.max(0.08, 1 - fadeProgress * 0.92);
              const scale = 1 - fadeProgress * 0.1;
              const shiftY = dir * fadeProgress * 28;

              inner.style.opacity = opacity.toFixed(3);
              inner.style.transform =
                fadeProgress > 0.002
                  ? `translate3d(0, ${shiftY.toFixed(1)}px, 0) scale(${scale.toFixed(4)})`
                  : "";
              inner.style.pointerEvents = opacity < 0.25 ? "none" : "";
            } else {
              inner.style.opacity = "";
              inner.style.transform = "";
              inner.style.pointerEvents = "";
            }
          }
        }

        scenes.forEach((sec, idx) => {
          sec.classList.toggle("is-scene-active", idx === bestIdx);
        });
        railSections.forEach((s, idx) => {
          s.btn.classList.toggle("is-active", idx === bestIdx);
        });
      }
    }

    const requestTick = () => {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(updateOnScroll);
      }
    };

    updateOnScroll();
    window.addEventListener("scroll", requestTick, { passive: true });
    window.addEventListener("resize", requestTick, { passive: true });
  }

  function initScrollReveal() {
    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduced || typeof IntersectionObserver === "undefined") return;

    // On desktop homepage, portioned scene cross-fade handles all entrance/exit transitions smoothly
    const isDesktopHome =
      (document.body.getAttribute("data-page") || "") === "home" &&
      window.innerWidth >= 960 &&
      window.innerHeight >= 640;
    if (isDesktopHome) return;

    const targets = document.querySelectorAll(
      ".section-head, .metric-card, .card, .step-card, .hub-card, .benefit-item, .price-card, .choice-card, .faq-card, .dl-card, .callout, .doc-section"
    );
    if (!targets.length) return;

    const groupCounters = new WeakMap();
    targets.forEach((el) => {
      const parent = el.parentElement;
      const idx = parent ? (groupCounters.get(parent) || 0) : 0;
      if (parent) groupCounters.set(parent, idx + 1);
      el.classList.add("nv-reveal");
      el.style.setProperty("--reveal-delay", `${Math.min(idx, 5) * 90}ms`);
    });

    const observer = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("is-visible");
            observer.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.08, rootMargin: "0px 0px -42px 0px" }
    );

    targets.forEach((el) => observer.observe(el));
  }

  function formatBytes(bytes) {
    if (!bytes || typeof bytes !== "number") return "";
    const mb = bytes / (1024 * 1024);
    return `${mb.toFixed(1)} MB`;
  }

  function isSafeGithubDownloadUrl(u) {
    if (typeof u !== "string") return false;
    try {
      const parsed = new URL(u);
      return (
        parsed.origin === "https://github.com" &&
        parsed.pathname.startsWith("/lllPredatorlll/NeuroVeil-VPN/releases/download/")
      );
    } catch (_) {
      return false;
    }
  }

  async function initLatestRelease() {
    const versionEls = document.querySelectorAll("[data-release-version]");
    const dlWinSetup = document.getElementById("dlWinSetup");
    const dlWinPortable = document.getElementById("dlWinPortable");
    const dlAndroid = document.getElementById("dlAndroid");
    if (!versionEls.length && !dlWinSetup) return;

    const CACHE_KEY = "nv_latest_release_v1";
    const CACHE_TTL_MS = 15 * 60 * 1000;

    function applyRelease(release) {
      if (!release || typeof release !== "object") return;
      const tag = typeof release.tag_name === "string" ? release.tag_name : "";
      if (tag) {
        versionEls.forEach((el) => {
          el.textContent = tag.startsWith("v") ? tag : `v${tag}`;
        });
      }

      const dateEl = document.getElementById("releaseDateText");
      if (dateEl && release.published_at) {
        const parsedDate = new Date(release.published_at);
        if (!Number.isNaN(parsedDate.getTime())) {
          const dateStr = parsedDate.toISOString().slice(0, 10);
          dateEl.textContent = `GitHub Releases • ${dateStr} • Windows & Android`;
        }
      }

      const assets = Array.isArray(release.assets) ? release.assets : [];
      const winSetup = assets.find((a) => /setup\.exe$/i.test(a.name || ""));
      const winPortable = assets.find((a) => /^neuroveil\.exe$/i.test(a.name || "") || /portable.*\.(zip|exe)$/i.test(a.name || ""));
      const androidApk = assets.find((a) => /\.apk$/i.test(a.name || ""));

      if (winSetup && dlWinSetup && isSafeGithubDownloadUrl(winSetup.browser_download_url)) {
        dlWinSetup.href = winSetup.browser_download_url;
        const meta = document.getElementById("dlWinSetupMeta");
        if (meta) meta.textContent = `${winSetup.name} (${formatBytes(winSetup.size)})`;
      }
      if (winPortable && dlWinPortable && isSafeGithubDownloadUrl(winPortable.browser_download_url)) {
        dlWinPortable.href = winPortable.browser_download_url;
        const meta = document.getElementById("dlWinPortableMeta");
        if (meta) meta.textContent = `${winPortable.name} (${formatBytes(winPortable.size)})`;
      }
      if (androidApk && dlAndroid && isSafeGithubDownloadUrl(androidApk.browser_download_url)) {
        dlAndroid.href = androidApk.browser_download_url;
        const meta = document.getElementById("dlAndroidMeta");
        if (meta) meta.textContent = `${androidApk.name} (${formatBytes(androidApk.size)})`;
      }
    }

    try {
      try {
        const cachedRaw = sessionStorage.getItem(CACHE_KEY);
        if (cachedRaw) {
          const cached = JSON.parse(cachedRaw);
          if (cached && cached.ts && Date.now() - cached.ts < CACHE_TTL_MS && cached.data) {
            applyRelease(cached.data);
            return;
          }
        }
      } catch (_) {}

      const resp = await fetch(GITHUB_LATEST_API, {
        headers: { Accept: "application/vnd.github+json" }
      });
      if (!resp.ok) return;
      const release = await resp.json();
      applyRelease(release);
      try {
        sessionStorage.setItem(CACHE_KEY, JSON.stringify({ ts: Date.now(), data: release }));
      } catch (_) {}
    } catch (_) {
      // Fallback links to /releases/latest stay active automatically.
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    initLangSwitch();
    initMobileMenu();
    initHeaderScroll();
    init3DNeuralWorld();
    initNeuralShowcase();
    initPricingToggle();
    initHeroCanvas();
    initInteractiveCards();
    initScrollExperience();
    initScrollReveal();
    initLatestRelease();
  });
})();
