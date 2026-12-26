(() => {
  const STORAGE_KEY = "neuroveil_site_lang";
  const GITHUB_LATEST_API = "https://api.github.com/repos/lllPredatorlll/NeuroVeil-VPN/releases/latest";

  let currentLang = "ru";
  let activePreviewKey = "gaming";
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

  function renderPricing(months) {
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

      if (valEl) valEl.textContent = formatRub(discounted);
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
          renderPricing(months);
        }
      });
    });

    renderPricing(activeBillingMonths);
  }

  const previewPresets = {
    gaming: {
      ru: {
        name: "Игры и Discord",
        transport: "Discord и браузер через VPN • игры идут напрямую",
        ping: "+0 мс",
        pingLabel: "к пингу игр",
        mode: "По программам",
        shield: "Включена",
        facade: "Напрямую"
      },
      en: {
        name: "Gaming & Discord",
        transport: "Discord & browser via VPN • games stay direct",
        ping: "+0 ms",
        pingLabel: "game ping",
        mode: "Per-App",
        shield: "Active",
        facade: "Direct"
      },
      border: "rgba(16, 185, 129, 0.30)",
      glow: "radial-gradient(circle at 50% 0%, rgba(16, 185, 129, 0.16), rgba(14, 165, 233, 0.04) 65%, transparent)",
      accent: "#34d399"
    },
    streaming: {
      ru: {
        name: "Видео и браузер",
        transport: "Высокая скорость для 4K-видео и сайтов",
        ping: "28 мс",
        pingLabel: "отклик",
        mode: "Умный выбор",
        shield: "TLS 1.3",
        facade: "Авто"
      },
      en: {
        name: "Video & Browsing",
        transport: "High speed for 4K streaming and everyday web",
        ping: "28 ms",
        pingLabel: "latency",
        mode: "Smart Auto",
        shield: "TLS 1.3",
        facade: "Auto"
      },
      border: "rgba(14, 165, 233, 0.30)",
      glow: "radial-gradient(circle at 50% 0%, rgba(14, 165, 233, 0.17), rgba(139, 92, 246, 0.04) 65%, transparent)",
      accent: "#38bdf8"
    },
    strict: {
      ru: {
        name: "Публичный Wi-Fi и мобильные сети",
        transport: "Усиленное шифрование и защита трафика в открытых точках доступа",
        ping: "34 мс",
        pingLabel: "отклик",
        mode: "Защищённый",
        shield: "Усиленный",
        facade: "HTTPS"
      },
      en: {
        name: "Public Wi-Fi & Mobile",
        transport: "Enhanced encryption and traffic protection on public hotspots",
        ping: "34 ms",
        pingLabel: "latency",
        mode: "Protected",
        shield: "Enhanced",
        facade: "HTTPS"
      },
      border: "rgba(139, 92, 246, 0.32)",
      glow: "radial-gradient(circle at 50% 0%, rgba(139, 92, 246, 0.17), rgba(14, 165, 233, 0.04) 65%, transparent)",
      accent: "#c4b5fd"
    },
    full: {
      ru: {
        name: "Защита всего устройства",
        transport: "Весь трафик зашифрован • местные сервисы работают без сбоев",
        ping: "31 мс",
        pingLabel: "отклик",
        mode: "Вся система",
        shield: "Kill Switch",
        facade: "Без утечек"
      },
      en: {
        name: "Full Device Shield",
        transport: "All traffic encrypted • local services stay accessible",
        ping: "31 ms",
        pingLabel: "latency",
        mode: "System-Wide",
        shield: "Kill Switch",
        facade: "No Leaks"
      },
      border: "rgba(245, 158, 11, 0.30)",
      glow: "radial-gradient(circle at 50% 0%, rgba(245, 158, 11, 0.15), rgba(16, 185, 129, 0.04) 65%, transparent)",
      accent: "#fbbf24"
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

  function renderPreview(key) {
    const preset = previewPresets[key];
    if (!preset) return;
    activePreviewKey = key;

    const copy = preset[currentLang] || preset.ru;
    const box = document.getElementById("previewBox");
    const elName = document.getElementById("previewProtoName");
    const elTransport = document.getElementById("previewProtoTransport");
    const elPing = document.getElementById("previewPing");
    const elPingLabel = document.getElementById("previewPingLabel");
    const elMode = document.getElementById("previewMode");
    const elShield = document.getElementById("previewShield");
    const elFacade = document.getElementById("previewFacade");

    if (elName) elName.textContent = copy.name;
    if (elTransport) elTransport.textContent = copy.transport;
    if (elPing) {
      elPing.textContent = copy.ping;
      elPing.style.color = preset.accent;
    }
    if (elPingLabel) elPingLabel.textContent = copy.pingLabel;
    if (elMode) elMode.textContent = copy.mode;
    if (elShield) elShield.textContent = copy.shield;
    if (elFacade) elFacade.textContent = copy.facade;
    if (box) {
      box.style.borderColor = preset.border;
      box.style.background = preset.glow;
    }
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
      }
    };
    const titlePair = titles[page] || titles.home;
    document.title = titlePair[lang] || titlePair.ru;

    renderPreview(activePreviewKey);
    renderPricing(activeBillingMonths);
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

  function initProtocolPreview() {
    const tabs = document.querySelectorAll("[data-preview]");
    if (!tabs.length) return;

    tabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        const key = tab.getAttribute("data-preview");
        if (!previewPresets[key]) return;

        tabs.forEach((t) => t.classList.remove("active"));
        tab.classList.add("active");
        renderPreview(key);
      });
    });

    renderPreview(activePreviewKey);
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
    initProtocolPreview();
    initPricingToggle();
    initLatestRelease();
  });
})();
