import React, { useEffect, useState } from "react";
import { BookOpen, X, ExternalLink } from "lucide-react";

interface ArchSection {
  title: string;
  items: string[];
}

interface ArchDocument {
  title: string;
  subtitle: string;
  badge: string;
  sections: ArchSection[];
  footerNote: string;
  closeLabel: string;
  openGithubLabel: string;
}

const ARCH_DOCS: Record<"ru" | "en", ArchDocument> = {
  ru: {
    title: "Как работает NeuroVeil VPN",
    subtitle: "Архитектура, сетевой стек и технологии",
    badge: "Tauri v2 • Rust • sing-box-lx • veil-proto",
    sections: [
      {
        title: "1. Гибридная архитектура и стек",
        items: [
          "Frontend (React 18 + TypeScript + Vite + Tailwind): адаптивный интерфейс для Windows (с поддержкой Windows Acrylic) и Android.",
          "Нативный бэкенд (Rust + Tokio): управление жизненным циклом туннелей, локальные протокольные шлюзы, встроенный WinpkFilter-движок, SSH-деплоер и криптография.",
          "Прокси-ядро: sing-box-lx 1.14+ на Windows и встроенный libbox на Android — маршрутизация, DNS, динамические rule_set и поддержка VLESS / Hysteria2 / AmneziaWG / WireGuard.",
          "Крейт veil-proto (quinn, rustls, h2, ring): клиентская и серверная реализация фирменных протоколов Veil Hybrid и Obscure Stealth.",
        ],
      },
      {
        title: "2. Поддерживаемые VPN-протоколы (8 режимов)",
        items: [
          "Veil Hybrid: QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) с авто-фоллбэком в TLS 1.3 HTTP/2, HMAC anti-replay, умным паддингом и HTTPS-фасадом.",
          "Obscure Stealth: TLS 1.3 HTTP/2 и Split-HTTP (<10 КБ POST + GET) с поддержкой CDN/Relay против 16 КБ отсечки и блокировок UDP.",
          "Enigma v2 «Hydra» (.nvkey): пул параллельных TLS/H2 микро-потоков с ротацией портов (443, 8443, 2053, 2083, 2087, 2096).",
          "Гибрид AWG + VLESS Reality (detour): инкапсуляция AmneziaWG/WireGuard внутри TLS 1.3 VLESS Reality (xtls-rprx-vision + xudp).",
          "AmneziaWG 3.1 / WireGuard, VLESS Reality (Chrome uTLS), Hysteria 2 (Salamander + Port Hopping) и каскадный «Мост 2-Hop».",
        ],
      },
      {
        title: "3. Перехват трафика (Windows и Android)",
        items: [
          "WinpkFilter (Windows): встроенный Rust-движок поверх драйвера \\\\.\\NDISRD — перехватывает только исходящий трафик (TCP + UDP) выбранных .exe с наследованием дочерних PID; остальные программы и игры работают напрямую в ядре Windows.",
          "TUN-режим (Windows): виртуальный L3-интерфейс wintun.dll со стеком mixed (TCP в ядре Windows, UDP Full Cone в gVisor), защитой от self-loop и Kill Switch.",
          "System Proxy (Windows): лёгкий режим без прав администратора через 127.0.0.1:2080.",
          "Android: нативный Android VpnService + встроенный libbox, Split Tunneling по пакетам приложений, QR-сканер и плитка быстрых настроек.",
        ],
      },
      {
        title: "4. Раздельное туннелирование и горячие правила",
        items: [
          "Два режима маршрутизации: «Только выбранное через VPN» (с возможностью прямых исключений по доменам/IP внутри выбранных программ) и «Весь трафик через VPN» (с исключениями мимо VPN).",
          "Динамические rule_set-файлы (rules_*.json) обновляются атомарно (MoveFileExW) и применяются «на лету» через fsnotify без разрыва соединений.",
          "Умный sniff (HTTP/TLS/QUIC) включается только при наличии доменных правил, не добавляя задержек остальному трафику.",
        ],
      },
      {
        title: "5. Автодеплой VPS, безопасность и надёжность",
        items: [
          "Автодеплой VPS по SSH (напрямую или через активный VPN): автонастройка протоколов, UFW, ядерной блокировки нежелательных направлений (ipset/iptables + --block-ru) и исключений, Live-мониторинг и аудит SSH.",
          "Защита клиента: шифрование SSH-ключей через Windows DPAPI, TOFU-пиннинг хост-ключей (ssh_known_hosts.json), строгий CSP, атомарное обновление ядра sing-box с проверкой запуска, детектор сторонних VPN и 3-шаговая проверка ключей.",
        ],
      },
    ],
    footerNote: "Подробное техническое описание доступно в файле ARCHITECTURE.md в репозитории проекта.",
    closeLabel: "Закрыть",
    openGithubLabel: "Открыть ARCHITECTURE.md",
  },
  en: {
    title: "How NeuroVeil VPN Works",
    subtitle: "Architecture, Network Stack & Technologies",
    badge: "Tauri v2 • Rust • sing-box-lx • veil-proto",
    sections: [
      {
        title: "1. Hybrid Architecture & Stack",
        items: [
          "Frontend (React 18 + TypeScript + Vite + Tailwind): adaptive UI for Windows (with Windows Acrylic support) and Android.",
          "Native Backend (Rust + Tokio): tunnel lifecycle orchestration, local protocol gateways, native WinpkFilter engine, SSH VPS deployer, and cryptography.",
          "Proxy Core: sing-box-lx 1.14+ on Windows and embedded libbox on Android for routing, DNS, dynamic rule sets, and VLESS / Hysteria2 / AmneziaWG / WireGuard.",
          "veil-proto crate (quinn, rustls, h2, ring): client & server implementation of Veil Hybrid and Obscure Stealth protocols.",
        ],
      },
      {
        title: "2. Supported VPN Protocols (8 Modes)",
        items: [
          "Veil Hybrid: QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) with automatic TLS 1.3 HTTP/2 fallback, HMAC anti-replay auth, smart padding, and HTTPS facade.",
          "Obscure Stealth: TLS 1.3 HTTP/2 & Split-HTTP (<10 KB POST + GET) with CDN/Relay support against 16 KB cutoffs and UDP throttling.",
          "Enigma v2 Hydra (.nvkey): multi-port TLS/H2 microflow pool with rapid port rotation (443, 8443, 2053, 2083, 2087, 2096).",
          "AWG + VLESS Reality Hybrid (detour): encapsulates AmneziaWG/WireGuard inside TLS 1.3 VLESS Reality (xtls-rprx-vision + xudp).",
          "AmneziaWG 3.1 / WireGuard, VLESS Reality (Chrome uTLS), Hysteria 2 (Salamander + Port Hopping), and 2-Hop Bridge chaining.",
        ],
      },
      {
        title: "3. Traffic Interception (Windows & Android)",
        items: [
          "WinpkFilter (Windows): native Rust engine over \\\\.\\NDISRD capturing only outbound TCP/UDP of selected .exe processes (with child-PID inheritance); non-tunneled apps and games stay 100% in the Windows kernel.",
          "TUN Mode (Windows): wintun.dll L3 interface with mixed stack (kernel TCP, gVisor Full-Cone UDP), self-loop guard, and Kill Switch.",
          "System Proxy (Windows): lightweight non-admin mode via 127.0.0.1:2080.",
          "Android: native Android VpnService + embedded libbox, per-app Split Tunneling, QR scanner, and Quick Settings Tile.",
        ],
      },
      {
        title: "4. Split Tunneling & Live Rule Reload",
        items: [
          "Two routing modes: Selected Apps/Targets via VPN (with direct domain/IP overrides inside proxied apps) and All Traffic via VPN (with direct exclusions).",
          "Dynamic rule_set files (rules_*.json) are atomically replaced (MoveFileExW) and reloaded live via fsnotify without dropping connections.",
          "Smart sniffing (HTTP/TLS/QUIC) activates only when domain rules are configured, avoiding overhead on other flows.",
        ],
      },
      {
        title: "5. VPS Auto-Deploy, Security & Reliability",
        items: [
          "One-click SSH VPS Auto-Deploy (direct or through active VPN): protocols, UFW, kernel-level route filtering (ipset/iptables + --block-ru) with custom exceptions, lightweight Live monitoring, and SSH login audit.",
          "Client security: Windows DPAPI encryption for saved SSH keys, TOFU host-key pinning (ssh_known_hosts.json), strict CSP, atomic sing-box core updates with startup verification, third-party VPN detector, and 3-step key validation.",
        ],
      },
    ],
    footerNote: "Full technical documentation is also available in ARCHITECTURE.md in the project repository.",
    closeLabel: "Close",
    openGithubLabel: "Open ARCHITECTURE.md",
  },
};

interface AppArchitectureModalProps {
  open: boolean;
  initialLang: "ru" | "en";
  isLightTheme: boolean;
  onClose: () => void;
  onOpenExternalUrl: (url: string) => void;
}

export const AppArchitectureModal: React.FC<AppArchitectureModalProps> = ({
  open,
  initialLang,
  isLightTheme,
  onClose,
  onOpenExternalUrl,
}) => {
  const [docLang, setDocLang] = useState<"ru" | "en">(initialLang);

  useEffect(() => {
    if (open) {
      setDocLang(initialLang);
    }
  }, [open, initialLang]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const doc = ARCH_DOCS[docLang];
  const githubArchUrl =
    "https://github.com/lllPredatorlll/NeuroVeil-VPN/blob/main/ARCHITECTURE.md";

  return (
    <div
      className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-3 animate-fade-in"
      onClick={onClose}
    >
      <div
        className={`w-full max-w-lg max-h-[88vh] rounded-2xl border shadow-2xl flex flex-col overflow-hidden ${
          isLightTheme
            ? "bg-white border-slate-200 text-slate-900"
            : "bg-[#0d1322] border-white/15 text-slate-100"
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          className={`px-4 py-3 border-b flex items-center justify-between gap-2 shrink-0 ${
            isLightTheme ? "border-slate-200 bg-slate-50" : "border-white/10 bg-black/25"
          }`}
        >
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-cyan-500/15 flex items-center justify-center shrink-0">
              <BookOpen className="w-4 h-4 text-cyan-400" />
            </div>
            <div className="min-w-0">
              <h3 className={`text-sm font-bold truncate ${isLightTheme ? "text-slate-900" : "text-white"}`}>
                {doc.title}
              </h3>
              <p className="text-[10.5px] text-slate-400 truncate">{doc.subtitle}</p>
            </div>
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            <div
              className={`flex items-center p-0.5 rounded-lg border text-[10px] font-bold ${
                isLightTheme ? "bg-slate-200/80 border-slate-300" : "bg-black/40 border-white/10"
              }`}
            >
              <button
                type="button"
                onClick={() => setDocLang("ru")}
                className={`px-2 py-0.5 rounded-md transition cursor-pointer ${
                  docLang === "ru"
                    ? "bg-cyan-600 text-white keep-white"
                    : isLightTheme
                    ? "text-slate-600 hover:text-slate-900"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                RU
              </button>
              <button
                type="button"
                onClick={() => setDocLang("en")}
                className={`px-2 py-0.5 rounded-md transition cursor-pointer ${
                  docLang === "en"
                    ? "bg-cyan-600 text-white keep-white"
                    : isLightTheme
                    ? "text-slate-600 hover:text-slate-900"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                EN
              </button>
            </div>
            <button
              type="button"
              onClick={onClose}
              className={`w-7 h-7 rounded-lg flex items-center justify-center transition cursor-pointer ${
                isLightTheme
                  ? "text-slate-500 hover:bg-slate-200 hover:text-slate-900"
                  : "text-slate-400 hover:bg-white/10 hover:text-white"
              }`}
              title={doc.closeLabel}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-4 space-y-3 text-xs leading-relaxed">
          <div
            className={`px-3 py-2 rounded-xl border text-[10.5px] font-mono text-center ${
              isLightTheme
                ? "bg-cyan-50 border-cyan-200 text-cyan-800"
                : "bg-cyan-500/10 border-cyan-500/25 text-cyan-200"
            }`}
          >
            {doc.badge}
          </div>

          {doc.sections.map((section) => (
            <div
              key={section.title}
              className={`p-3 rounded-xl border space-y-1.5 ${
                isLightTheme
                  ? "bg-slate-50/90 border-slate-200/80"
                  : "bg-white/[0.03] border-white/8"
              }`}
            >
              <h4
                className={`text-xs font-bold ${
                  isLightTheme ? "text-slate-900" : "text-white"
                }`}
              >
                {section.title}
              </h4>
              <ul className="space-y-1.5">
                {section.items.map((item, idx) => (
                  <li
                    key={idx}
                    className={`text-[11px] leading-relaxed pl-3 relative ${
                      isLightTheme ? "text-slate-700" : "text-slate-300"
                    }`}
                  >
                    <span className="absolute left-0 top-1.5 w-1.5 h-1.5 rounded-full bg-cyan-400/70" />
                    {item}
                  </li>
                ))}
              </ul>
            </div>
          ))}

          <p className="text-[10px] text-slate-400 pt-0.5">{doc.footerNote}</p>
        </div>

        {/* Footer */}
        <div
          className={`px-4 py-2.5 border-t flex items-center justify-between gap-2 shrink-0 ${
            isLightTheme ? "border-slate-200 bg-slate-50" : "border-white/10 bg-black/25"
          }`}
        >
          <button
            type="button"
            onClick={() => onOpenExternalUrl(githubArchUrl)}
            className={`h-8 px-3 rounded-xl text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer ${
              isLightTheme
                ? "bg-slate-200/80 hover:bg-slate-300/80 text-slate-800"
                : "nv-tonal-btn text-cyan-300 hover:text-cyan-200"
            }`}
          >
            <ExternalLink className="w-3.5 h-3.5" />
            {doc.openGithubLabel}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-4 rounded-xl bg-cyan-600 hover:bg-cyan-500 text-white text-[11px] font-semibold transition cursor-pointer keep-white"
          >
            {doc.closeLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
