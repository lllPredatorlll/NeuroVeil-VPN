(() => {
  const STORAGE_KEY = "neuroveil_site_lang";
  const GITHUB_LATEST_API = "https://api.github.com/repos/lllPredatorlll/NeuroVeil-VPN/releases/latest";

  function detectInitialLang() {
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved === "ru" || saved === "en") return saved;
    } catch (_) {}
    const browser = (navigator.language || "ru").toLowerCase();
    return browser.startsWith("ru") || browser.startsWith("uk") || browser.startsWith("be") ? "ru" : "en";
  }

  function applyLang(lang) {
    document.documentElement.lang = lang;
    try {
      localStorage.setItem(STORAGE_KEY, lang);
    } catch (_) {}

    document.querySelectorAll("[data-set-lang]").forEach((btn) => {
      btn.classList.toggle("active", btn.getAttribute("data-set-lang") === lang);
    });

    const page = document.body.getAttribute("data-page") || "home";
    if (page === "privacy") {
      document.title = lang === "en"
        ? "Privacy Policy — NeuroVeil VPN"
        : "Политика конфиденциальности — NeuroVeil VPN";
    } else if (page === "architecture") {
      document.title = lang === "en"
        ? "Architecture & Technology — NeuroVeil VPN"
        : "Архитектура и технологии — NeuroVeil VPN";
    } else {
      document.title = lang === "en"
        ? "NeuroVeil VPN — Next-Gen Cross-Platform VPN Client"
        : "NeuroVeil VPN — Кроссплатформенный VPN-клиент нового поколения";
    }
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

    const presets = {
      veil: {
        name: "Veil Hybrid",
        transport: "QUIC/H3 BBR + TLS 1.3 H2 Fallback",
        ping: "28 ms",
        mode: "Per-App",
        shield: "HMAC + Pad",
        facade: "HTTPS 443",
        border: "rgba(16, 185, 129, 0.28)",
        glow: "radial-gradient(circle at 50% 0%, rgba(16, 185, 129, 0.16), rgba(14, 165, 233, 0.04) 65%, transparent)",
        accent: "#34d399"
      },
      obscure: {
        name: "Obscure Stealth",
        transport: "TLS 1.3 Split-HTTP (<10 KB) • CDN",
        ping: "34 ms",
        mode: "CDN Relay",
        shield: "DPI Split",
        facade: "Cloudflare",
        border: "rgba(14, 165, 233, 0.30)",
        glow: "radial-gradient(circle at 50% 0%, rgba(14, 165, 233, 0.17), rgba(139, 92, 246, 0.04) 65%, transparent)",
        accent: "#38bdf8"
      },
      hydra: {
        name: "Enigma v2 Hydra",
        transport: "Multi-Port TLS 1.3 / HTTP2 Pool",
        ping: "31 ms",
        mode: "6 Ports",
        shield: "Rotation",
        facade: "HTTP Relay",
        border: "rgba(139, 92, 246, 0.32)",
        glow: "radial-gradient(circle at 50% 0%, rgba(139, 92, 246, 0.17), rgba(14, 165, 233, 0.04) 65%, transparent)",
        accent: "#c4b5fd"
      },
      awg: {
        name: "AWG + VLESS Reality",
        transport: "AmneziaWG Detour → TLS 1.3 Vision",
        ping: "37 ms",
        mode: "2-Layer",
        shield: "uTLS + HPK",
        facade: "Chrome TLS",
        border: "rgba(245, 158, 11, 0.30)",
        glow: "radial-gradient(circle at 50% 0%, rgba(245, 158, 11, 0.15), rgba(16, 185, 129, 0.04) 65%, transparent)",
        accent: "#fbbf24"
      }
    };

    const box = document.getElementById("previewBox");
    const elName = document.getElementById("previewProtoName");
    const elTransport = document.getElementById("previewProtoTransport");
    const elPing = document.getElementById("previewPing");
    const elMode = document.getElementById("previewMode");
    const elShield = document.getElementById("previewShield");
    const elFacade = document.getElementById("previewFacade");

    tabs.forEach((tab) => {
      tab.addEventListener("click", () => {
        const key = tab.getAttribute("data-preview");
        const data = presets[key];
        if (!data) return;

        tabs.forEach((t) => t.classList.remove("active"));
        tab.classList.add("active");

        if (elName) elName.textContent = data.name;
        if (elTransport) elTransport.textContent = data.transport;
        if (elPing) {
          elPing.textContent = data.ping;
          elPing.style.color = data.accent;
        }
        if (elMode) elMode.textContent = data.mode;
        if (elShield) elShield.textContent = data.shield;
        if (elFacade) elFacade.textContent = data.facade;
        if (box) {
          box.style.borderColor = data.border;
          box.style.background = data.glow;
        }
      });
    });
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
        const dateStr = new Date(release.published_at).toISOString().slice(0, 10);
        dateEl.textContent = `GitHub Releases • ${dateStr} • Windows x64 & Android ARM64`;
      }

      const assets = Array.isArray(release.assets) ? release.assets : [];
      const winSetup = assets.find((a) => /setup\.exe$/i.test(a.name || ""));
      const winPortable = assets.find((a) => /^neuroveil\.exe$/i.test(a.name || "") || /portable.*\.(zip|exe)$/i.test(a.name || ""));
      const androidApk = assets.find((a) => /\.apk$/i.test(a.name || ""));

      if (winSetup && dlWinSetup) {
        dlWinSetup.href = winSetup.browser_download_url;
        const meta = document.getElementById("dlWinSetupMeta");
        if (meta) meta.textContent = `${winSetup.name} (${formatBytes(winSetup.size)})`;
      }
      if (winPortable && dlWinPortable) {
        dlWinPortable.href = winPortable.browser_download_url;
        const meta = document.getElementById("dlWinPortableMeta");
        if (meta) meta.textContent = `${winPortable.name} (${formatBytes(winPortable.size)})`;
      }
      if (androidApk && dlAndroid) {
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
    initLatestRelease();
  });
})();
