(() => {
  const STORAGE_KEY = "neuroveil_site_lang";
  const GITHUB_LATEST_API = "https://api.github.com/repos/lllPredatorlll/NeuroVeil-VPN/releases/latest";

  let currentLang = "ru";
  let activeNeuralKey = "gaming";
  let activeBillingMonths = 1;
  let pricingInitialized = false;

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
        perEl.textContent = currentLang === "en" ? preset.enPeriod : preset.ruPeriod;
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

    renderPricing(activeBillingMonths, false);
    pricingInitialized = true;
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
      accent: "#fbbf24",
      border: "rgba(245, 158, 11, 0.42)",
      bg: "radial-gradient(circle at 12% 0%, rgba(245, 158, 11, 0.18), rgba(18, 16, 22, 0.76) 65%)"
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
      accent: "#fde68a",
      border: "rgba(253, 230, 138, 0.38)",
      bg: "radial-gradient(circle at 12% 0%, rgba(253, 230, 138, 0.16), rgba(18, 16, 22, 0.76) 65%)"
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
      accent: "#fdba74",
      border: "rgba(251, 146, 60, 0.4)",
      bg: "radial-gradient(circle at 12% 0%, rgba(251, 146, 60, 0.17), rgba(18, 16, 22, 0.76) 65%)"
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
      accent: "#f5cba7",
      border: "rgba(232, 168, 124, 0.42)",
      bg: "radial-gradient(circle at 12% 0%, rgba(232, 168, 124, 0.18), rgba(18, 16, 22, 0.76) 65%)"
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
      border: "rgba(245, 158, 11, 0.44)",
      bg: "radial-gradient(circle at 12% 0%, rgba(245, 158, 11, 0.19), rgba(18, 16, 22, 0.76) 65%)"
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
      accent: "#fde68a",
      border: "rgba(253, 230, 138, 0.4)",
      bg: "radial-gradient(circle at 12% 0%, rgba(253, 230, 138, 0.16), rgba(18, 16, 22, 0.76) 65%)"
    }
  };

  function detectInitialLang() {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved === "ru" || saved === "en") return saved;
    } catch (_) {}
    const browser = (navigator.language || "ru").toLowerCase();
    return browser.startsWith("ru") || browser.startsWith("uk") || browser.startsWith("be") ? "ru" : "en";
  }

  function renderNeuralReadout(key, animate = false) {
    const info = neuralNodesData[key];
    if (!info) return;
    activeNeuralKey = key;

    const copy = info[currentLang] || info.ru;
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
    currentLang = lang;
    document.documentElement.lang = lang;
    try {
      localStorage.setItem(STORAGE_KEY, lang);
    } catch (_) {}

    document.querySelectorAll("[data-set-lang]").forEach((btn) => {
      btn.classList.toggle("active", btn.getAttribute("data-set-lang") === lang);
    });

    const page = document.body.getAttribute("data-page") || "home";
    const titles = {
      home: {
        ru: "NeuroVeil VPN — Быстрый и простой VPN для Windows и Android",
        en: "NeuroVeil VPN — Fast & Simple VPN for Windows and Android"
      },
      features: {
        ru: "Функционал и продвинутые возможности — NeuroVeil VPN",
        en: "Advanced Features & Capabilities — NeuroVeil VPN"
      },
      premium: {
        ru: "NeuroVeil Premium — Тарифы и преимущества подписки",
        en: "NeuroVeil Premium — Plans & Subscription Benefits"
      },
      protocols: {
        ru: "Протоколы шифрования и транспорта — NeuroVeil VPN",
        en: "VPN Transport Protocols — NeuroVeil VPN"
      },
      modes: {
        ru: "Режимы работы и раздельное туннелирование — NeuroVeil VPN",
        en: "Capture Modes & Split Tunneling — NeuroVeil VPN"
      },
      vps: {
        ru: "Собственный VPS-сервер в 1 клик — NeuroVeil VPN",
        en: "1-Click Self-Hosted VPS — NeuroVeil VPN"
      },
      architecture: {
        ru: "Архитектура и технологии — NeuroVeil VPN",
        en: "Architecture & Technology — NeuroVeil VPN"
      },
      privacy: {
        ru: "Политика конфиденциальности — NeuroVeil VPN",
        en: "Privacy Policy — NeuroVeil VPN"
      },
      terms: {
        ru: "Условия использования, оферта и возврат — NeuroVeil VPN",
        en: "Terms of Service, Public Offer & Refund Policy — NeuroVeil VPN"
      },
      "payment-success": {
        ru: "Оплата прошла успешно — NeuroVeil VPN",
        en: "Payment Successful — NeuroVeil VPN"
      },
      "payment-fail": {
        ru: "Оплата не завершена — NeuroVeil VPN",
        en: "Payment Not Completed — NeuroVeil VPN"
      }
    };
    const titlePair = titles[page] || titles.home;
    document.title = titlePair[lang] || titlePair.ru;

    renderNeuralReadout(activeNeuralKey, false);
    renderPricing(activeBillingMonths, pricingInitialized);
    updateScrollRailLabels();
  }

  function initLangSwitch() {
    applyLang(detectInitialLang());
    document.querySelectorAll("[data-set-lang]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const next = btn.getAttribute("data-set-lang");
        if (next === "ru" || next === "en") applyLang(next);
      });
    });
  }

  function initMobileMenu() {
    const toggle = document.getElementById("menuToggle");
    const nav = document.getElementById("mobileNav");
    if (!toggle || !nav) return;

    toggle.addEventListener("click", () => {
      const open = nav.classList.toggle("open");
      toggle.setAttribute("aria-expanded", String(open));
    });

    nav.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", () => {
        nav.classList.remove("open");
        toggle.setAttribute("aria-expanded", "false");
      });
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
    const coreEl = document.getElementById("neuralCore");
    const nodeEls = Array.from(document.querySelectorAll("[data-neural-node]"));
    if (!stage || !canvas || !nodeEls.length) return;

    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const nodeKeys = nodeEls.map((el) => el.getAttribute("data-neural-node") || "");
    const ctx = canvas.getContext("2d");

    let width = 0;
    let height = 0;
    let dpr = 1;
    let visible = true;
    let userHovered = false;
    let rafId = 0;
    let autoTimer = 0;

    // Background decorative micro-neurons & traveling synaptic pulses
    let bgNeurons = [];
    let pulses = [];

    function getNodePositions() {
      const core = { x: width / 2, y: height / 2 };
      const orbOffsetY = width < 420 ? -9 : -11;
      const nodes = nodeEls.map((el) => {
        const nx = parseFloat(el.style.getPropertyValue("--nx")) || 50;
        const ny = parseFloat(el.style.getPropertyValue("--ny")) || 50;
        return {
          key: el.getAttribute("data-neural-node") || "",
          x: (nx / 100) * width,
          y: (ny / 100) * height + orbOffsetY
        };
      });
      return { core, nodes };
    }

    function spawnBurst(fromKey) {
      if (reduced) return;
      const { core, nodes } = getNodePositions();
      const src = nodes.find((n) => n.key === fromKey);
      if (!src) return;

      // Fire signal from active node -> core along exact axon curve, then ripple outward
      pulses.push({
        ax: src.x,
        ay: src.y,
        bx: core.x,
        by: core.y,
        t: 0,
        dir: 1,
        speed: 0.028,
        bright: true
      });
      nodes.forEach((n) => {
        if (n.key === fromKey) return;
        const dist = Math.hypot(n.x - src.x, n.y - src.y);
        if (dist < width * 0.65) {
          pulses.push({
            ax: src.x,
            ay: src.y,
            bx: n.x,
            by: n.y,
            t: -0.08 * Math.random(),
            dir: 1,
            speed: 0.02 + Math.random() * 0.01,
            bright: true
          });
        }
        pulses.push({
          ax: n.x,
          ay: n.y,
          bx: core.x,
          by: core.y,
          t: 1 + 0.35 + Math.random() * 0.15,
          dir: -1,
          speed: 0.022 + Math.random() * 0.008,
          bright: false
        });
      });
      if (pulses.length > 42) pulses = pulses.slice(-42);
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
        userHovered = true;
        activateNode(key, true);
      });
      btn.addEventListener("focus", () => {
        userHovered = true;
        activateNode(key, true);
      });
      btn.addEventListener("click", () => {
        userHovered = true;
        activateNode(key, true);
      });
    });

    stage.addEventListener("mouseleave", () => {
      userHovered = false;
    });

    renderNeuralReadout(activeNeuralKey, false);

    if (!reduced) {
      autoTimer = window.setInterval(() => {
        if (userHovered || document.hidden || !visible) return;
        const idx = nodeKeys.indexOf(activeNeuralKey);
        const nextKey = nodeKeys[(idx + 1) % nodeKeys.length];
        if (nextKey) activateNode(nextKey, true);
      }, 4600);
    }

    if (!ctx) return;

    function resize() {
      const rect = stage.getBoundingClientRect();
      width = Math.max(260, Math.floor(rect.width));
      height = Math.max(240, Math.floor(rect.height));
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      bgNeurons = Array.from({ length: 16 }, (_, i) => {
        const angle = (i / 16) * Math.PI * 2 + Math.random() * 0.4;
        const radX = width * (0.22 + Math.random() * 0.24);
        const radY = height * (0.2 + Math.random() * 0.26);
        return {
          x: width / 2 + Math.cos(angle) * radX,
          y: height / 2 + Math.sin(angle) * radY,
          vx: (Math.random() - 0.5) * 0.24,
          vy: (Math.random() - 0.5) * 0.2,
          r: 1.4 + Math.random() * 1.4,
          phase: Math.random() * Math.PI * 2
        };
      });
    }

    function drawCurve(ax, ay, bx, by, cx, cy, strokeStyle, lineWidth) {
      ctx.strokeStyle = strokeStyle;
      ctx.lineWidth = lineWidth;
      ctx.beginPath();
      ctx.moveTo(ax, ay);
      ctx.quadraticCurveTo(cx, cy, bx, by);
      ctx.stroke();
    }

    let frameTick = 0;
    function draw() {
      if (!visible || document.hidden) {
        rafId = 0;
        return;
      }
      frameTick += 1;
      ctx.clearRect(0, 0, width, height);

      const { core, nodes } = getNodePositions();

      // 1. Update & draw subtle background neural web
      for (let i = 0; i < bgNeurons.length; i++) {
        const b = bgNeurons[i];
        if (!reduced) {
          b.x += b.vx;
          b.y += b.vy;
          if (b.x < 12 || b.x > width - 12) b.vx *= -1;
          if (b.y < 12 || b.y > height - 12) b.vy *= -1;
        }
        for (let j = i + 1; j < bgNeurons.length; j++) {
          const c = bgNeurons[j];
          const d = Math.hypot(b.x - c.x, b.y - c.y);
          if (d < 110) {
            ctx.strokeStyle = `rgba(245, 185, 66, ${((1 - d / 110) * 0.12).toFixed(3)})`;
            ctx.lineWidth = 0.7;
            ctx.beginPath();
            ctx.moveTo(b.x, b.y);
            ctx.lineTo(c.x, c.y);
            ctx.stroke();
          }
        }
        const glow = 0.28 + 0.22 * Math.sin(frameTick * 0.03 + b.phase);
        ctx.fillStyle = `rgba(253, 230, 138, ${glow.toFixed(2)})`;
        ctx.beginPath();
        ctx.arc(b.x, b.y, b.r, 0, Math.PI * 2);
        ctx.fill();
      }

      // 2. Neighbor-to-neighbor axons between key neurons
      const activeIdx = nodes.findIndex((n) => n.key === activeNeuralKey);
      const ringOrder = [0, 1, 3, 5, 4, 2];
      for (let r = 0; r < ringOrder.length; r++) {
        const a = nodes[ringOrder[r]];
        const b = nodes[ringOrder[(r + 1) % ringOrder.length]];
        if (!a || !b) continue;
        const isLit = a.key === activeNeuralKey || b.key === activeNeuralKey;
        const midX = (a.x + b.x) / 2 + (core.x - (a.x + b.x) / 2) * 0.12;
        const midY = (a.y + b.y) / 2 + (core.y - (a.y + b.y) / 2) * 0.12;
        drawCurve(
          a.x,
          a.y,
          b.x,
          b.y,
          midX,
          midY,
          isLit ? "rgba(251, 191, 36, 0.42)" : "rgba(245, 158, 11, 0.14)",
          isLit ? 1.4 : 0.85
        );
      }

      // 3. Primary curved axons connecting every feature neuron to NeuroVeil Core
      nodes.forEach((n, idx) => {
        const isActive = idx === activeIdx;
        const dx = core.x - n.x;
        const dy = core.y - n.y;
        const cx = (n.x + core.x) / 2 - dy * 0.1;
        const cy = (n.y + core.y) / 2 + dx * 0.1;

        if (isActive) {
          const grad = ctx.createLinearGradient(n.x, n.y, core.x, core.y);
          grad.addColorStop(0, "rgba(254, 243, 199, 0.92)");
          grad.addColorStop(0.5, "rgba(245, 158, 11, 0.78)");
          grad.addColorStop(1, "rgba(253, 230, 138, 0.85)");
          drawCurve(n.x, n.y, core.x, core.y, cx, cy, grad, 2.2);
        } else {
          drawCurve(n.x, n.y, core.x, core.y, cx, cy, "rgba(245, 185, 66, 0.22)", 1.05);
        }
      });

      // 4. Spawn gentle ambient synaptic impulses continuously
      if (!reduced && frameTick % 24 === 0 && nodes.length) {
        const pick = nodes[Math.floor(Math.random() * nodes.length)];
        const toCore = Math.random() > 0.45;
        pulses.push({
          ax: pick.x,
          ay: pick.y,
          bx: core.x,
          by: core.y,
          t: toCore ? 0 : 1,
          dir: toCore ? 1 : -1,
          speed: 0.014 + Math.random() * 0.01,
          bright: pick.key === activeNeuralKey
        });
      }

      // 5. Render traveling golden synaptic sparks along exact Bezier axons
      const nextPulses = [];
      for (let i = 0; i < pulses.length; i++) {
        const p = pulses[i];
        p.t += p.speed * p.dir;
        if ((p.dir > 0 && p.t >= 1) || (p.dir < 0 && p.t <= 0)) continue;
        nextPulses.push(p);
        if (p.t < 0 || p.t > 1) continue;

        const dx = p.bx - p.ax;
        const dy = p.by - p.ay;
        const cx = (p.ax + p.bx) / 2 - dy * 0.1;
        const cy = (p.ay + p.by) / 2 + dx * 0.1;
        const omt = 1 - p.t;
        const px = omt * omt * p.ax + 2 * omt * p.t * cx + p.t * p.t * p.bx;
        const py = omt * omt * p.ay + 2 * omt * p.t * cy + p.t * p.t * p.by;

        const r = p.bright ? 4.2 : 2.8;
        const halo = ctx.createRadialGradient(px, py, 0, px, py, r * 3.2);
        halo.addColorStop(0, p.bright ? "rgba(255, 251, 235, 0.98)" : "rgba(253, 230, 138, 0.85)");
        halo.addColorStop(0.35, p.bright ? "rgba(245, 158, 11, 0.75)" : "rgba(245, 158, 11, 0.45)");
        halo.addColorStop(1, "rgba(245, 158, 11, 0)");
        ctx.fillStyle = halo;
        ctx.beginPath();
        ctx.arc(px, py, r * 3.2, 0, Math.PI * 2);
        ctx.fill();
      }
      pulses = nextPulses;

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

  function initHeroCanvas() {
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
            ctx.strokeStyle = `rgba(245, 185, 66, ${lineAlpha.toFixed(3)})`;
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
          ? `rgba(251, 191, 36, ${p.alpha.toFixed(2)})`
          : `rgba(254, 243, 199, ${(p.alpha * 0.85).toFixed(2)})`;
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

      el.addEventListener("mousemove", (e) => {
        const rect = el.getBoundingClientRect();
        const x = e.clientX - rect.left;
        const y = e.clientY - rect.top;
        el.style.setProperty("--mx", `${x.toFixed(1)}px`);
        el.style.setProperty("--my", `${y.toFixed(1)}px`);

        const rx = ((y / rect.height) - 0.5) * -5.2;
        const ry = ((x / rect.width) - 0.5) * 5.2;
        el.style.transform = `perspective(900px) rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg) translateY(-3px)`;
      });

      el.addEventListener("mouseleave", () => {
        el.style.transform = "";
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

  function updateScrollRailLabels() {
    document.querySelectorAll("[data-rail-target]").forEach((btn) => {
      const id = btn.getAttribute("data-rail-target") || "top";
      const labelEl = btn.querySelector(".scroll-rail-label");
      const dict = scrollRailLabels[id];
      if (dict) {
        const text = dict[currentLang] || dict.ru;
        if (labelEl) labelEl.textContent = text;
        btn.setAttribute("aria-label", text);
      }
    });
    const cueText = document.querySelector("[data-scroll-cue-text]");
    if (cueText) {
      cueText.textContent = currentLang === "en" ? "Scroll to explore" : "Листайте вниз";
    }
  }

  function initScrollExperience() {
    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const isHome = (document.body.getAttribute("data-page") || "") === "home";

    // 1. Top golden reading progress bar
    const progressWrap = document.createElement("div");
    progressWrap.className = "scroll-progress";
    progressWrap.setAttribute("aria-hidden", "true");
    const progressBar = document.createElement("div");
    progressBar.className = "scroll-progress-bar";
    progressWrap.appendChild(progressBar);
    document.body.appendChild(progressWrap);

    // 2. Hero scroll-cue pill on homepage
    let scrollCue = null;
    const heroEl = isHome ? document.querySelector(".hero") : null;
    const heroGrid = heroEl ? heroEl.querySelector(".hero-grid") : null;
    if (heroEl && !reduced) {
      const cueWrap = document.createElement("div");
      cueWrap.className = "scroll-cue-wrap";
      scrollCue = document.createElement("button");
      scrollCue.type = "button";
      scrollCue.className = "scroll-cue";
      scrollCue.innerHTML =
        '<span class="scroll-mouse" aria-hidden="true"></span><span data-scroll-cue-text>Листайте вниз</span>';
      scrollCue.addEventListener("click", () => {
        const next = document.getElementById("features") || document.querySelector(".metrics-strip");
        if (next) next.scrollIntoView({ behavior: "smooth", block: "start" });
      });
      cueWrap.appendChild(scrollCue);
      heroEl.appendChild(cueWrap);
    }

    // 3. Right-side interactive section navigation rail on homepage
    const railSections = [];
    if (isHome) {
      const rail = document.createElement("nav");
      rail.className = "scroll-rail";
      rail.setAttribute("aria-label", "Section navigation");

      const candidates = [
        { id: "top", el: heroEl },
        { id: "features", el: document.getElementById("features") },
        { id: "choices", el: document.getElementById("choices") },
        { id: "how-it-works", el: document.getElementById("how-it-works") },
        { id: "download", el: document.getElementById("download") }
      ].filter((item) => Boolean(item.el));

      candidates.forEach((item, idx) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = idx === 0 ? "scroll-rail-btn is-active" : "scroll-rail-btn";
        btn.setAttribute("data-rail-target", item.id);
        const dict = scrollRailLabels[item.id] || { ru: item.id, en: item.id };
        btn.setAttribute("aria-label", dict.ru);
        btn.innerHTML = `<span class="scroll-rail-label">${dict[currentLang] || dict.ru}</span><span class="scroll-rail-dot"></span>`;
        btn.addEventListener("click", () => {
          if (item.id === "top") {
            window.scrollTo({ top: 0, behavior: "smooth" });
          } else if (item.el) {
            item.el.scrollIntoView({ behavior: "smooth", block: "start" });
          }
        });
        rail.appendChild(btn);
        railSections.push({ id: item.id, el: item.el, btn });
      });

      if (railSections.length >= 2) {
        document.body.appendChild(rail);
      }
    }

    updateScrollRailLabels();

    // 4. Band golden beam divider reveal
    const bands = document.querySelectorAll("section.band");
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

    // 5. Smooth RAF scroll handler: progress bar, aura parallax, hero depth & active rail dot
    let ticking = false;
    function updateOnScroll() {
      ticking = false;
      const y = window.scrollY || window.pageYOffset || 0;
      const docHeight = Math.max(
        1,
        document.documentElement.scrollHeight - window.innerHeight
      );
      const pct = Math.max(0, Math.min(1, y / docHeight));
      progressBar.style.transform = `scaleX(${pct.toFixed(4)})`;

      if (scrollCue) {
        scrollCue.classList.toggle("is-hidden", y > 80);
      }

      if (!reduced) {
        // Subtle parallax shift for ambient gold aura
        const auraShift = Math.min(180, y * 0.14);
        document.body.style.setProperty("--aura-shift", `${auraShift.toFixed(1)}px`);

        // Subtle cinematic hero depth glide as user scrolls past top
        if (heroGrid && window.innerWidth > 980) {
          const heroFade = Math.max(0, Math.min(1, y / 560));
          const heroY = heroFade * 36;
          const heroOpacity = 1 - heroFade * 0.42;
          heroGrid.style.transform = heroFade > 0.002 ? `translate3d(0, ${heroY.toFixed(1)}px, 0)` : "";
          heroGrid.style.opacity = heroFade > 0.002 ? heroOpacity.toFixed(3) : "";
        } else if (heroGrid) {
          heroGrid.style.transform = "";
          heroGrid.style.opacity = "";
        }
      }

      if (railSections.length) {
        const probe = y + window.innerHeight * 0.36;
        let currentId = railSections[0].id;
        for (let i = 0; i < railSections.length; i++) {
          const s = railSections[i];
          const top = s.id === "top" ? 0 : s.el.getBoundingClientRect().top + y;
          if (probe >= top - 40) currentId = s.id;
        }
        railSections.forEach((s) => {
          s.btn.classList.toggle("is-active", s.id === currentId);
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

  function initMetricCounters() {
    const reduced =
      window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduced || typeof IntersectionObserver === "undefined") return;

    const counterEls = document.querySelectorAll(".metric-val");
    if (!counterEls.length) return;

    const animateNumeric = (el) => {
      const text = (el.textContent || "").trim();
      const match = /^(\d+)$/.exec(text);
      if (!match) return;
      const target = Number(match[1]);
      if (!Number.isFinite(target) || target <= 1 || target > 10000) return;

      const start = performance.now();
      const duration = 850;
      const tick = (now) => {
        const progress = Math.min(1, (now - start) / duration);
        const eased = 1 - Math.pow(1 - progress, 3);
        el.textContent = String(Math.round(target * eased));
        if (progress < 1) {
          window.requestAnimationFrame(tick);
        } else {
          el.textContent = String(target);
        }
      };
      el.textContent = "0";
      window.requestAnimationFrame(tick);
    };

    const obs = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            animateNumeric(entry.target);
            obs.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.3 }
    );

    counterEls.forEach((el) => obs.observe(el));
  }

  function formatBytes(bytes) {
    if (!bytes || typeof bytes !== "number") return "";
    const mb = bytes / (1024 * 1024);
    return `${mb.toFixed(1)} MB`;
  }

  async function initLatestRelease() {
    const versionEls = document.querySelectorAll("[data-release-version]");
    const dlWinSetup = document.getElementById("dlWinSetup");
    const dlWinPortable = document.getElementById("dlWinPortable");
    const dlAndroid = document.getElementById("dlAndroid");
    if (!versionEls.length && !dlWinSetup) return;

    try {
      const resp = await fetch(GITHUB_LATEST_API, {
        headers: { Accept: "application/vnd.github+json" }
      });
      if (!resp.ok) return;
      const release = await resp.json();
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

      const isSafeGithubDownloadUrl = (u) =>
        typeof u === "string" &&
        u.startsWith("https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/download/");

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
    } catch (_) {
      // Fallback links to /releases/latest stay active automatically.
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    initLangSwitch();
    initMobileMenu();
    initHeaderScroll();
    initNeuralShowcase();
    initPricingToggle();
    initHeroCanvas();
    initInteractiveCards();
    initScrollExperience();
    initScrollReveal();
    initMetricCounters();
    initLatestRelease();
  });
})();
