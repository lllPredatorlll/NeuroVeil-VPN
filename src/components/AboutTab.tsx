import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Bookmark,
  Check,
  CheckCircle2,
  ClipboardCheck,
  Cpu,
  Download,
  ExternalLink,
  FileText,
  Info,
  Layers,
  MessageSquare,
  RefreshCw,
  Server,
  ShieldAlert,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Zap,
} from "lucide-react";
import appIconLogo from "../assets/app-icon.png";
import modieSoftwareLogo from "../assets/modie-software-logo.jpg";
import { Language } from "../locales";
import { Theme } from "../themes";
import { AppUpdateInfo } from "../types";
import { formatBytes } from "../utils/formatters";

export interface AboutTabProps {
  appVersion: string;
  appBuild: string;
  currentTheme: Theme;
  isMobilePlatform: boolean;
  language: Language;
  updateInfo: AppUpdateInfo | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  lastUpdateCheck: string | null;
  autoCheckUpdates: boolean;
  autoInstallUpdates: boolean;
  onCheckUpdate: (silent?: boolean) => void;
  onInstallUpdate: () => void;
  onUpdateSystemSettings: (patch: {
    autoCheckUpdates?: boolean;
    autoInstallUpdates?: boolean;
  }) => void;
  onOpenExternalUrl: (url: string) => void;
  onStartOnboardingTour: () => void;
  onOpenArchitectureDoc: (lang: "ru" | "en") => void;
  onOpenPrivacyPolicy: (lang: "ru" | "en") => void;
}

export const AboutTab: React.FC<AboutTabProps> = ({
  appVersion,
  appBuild,
  currentTheme,
  isMobilePlatform,
  language,
  updateInfo,
  checkingUpdate,
  installingUpdate,
  lastUpdateCheck,
  autoCheckUpdates,
  autoInstallUpdates,
  onCheckUpdate,
  onInstallUpdate,
  onUpdateSystemSettings,
  onOpenExternalUrl,
  onStartOnboardingTour,
  onOpenArchitectureDoc,
  onOpenPrivacyPolicy,
}) => {
  const [diagCopying, setDiagCopying] = useState(false);
  const [diagCopied, setDiagCopied] = useState(false);
  const diagTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (diagTimerRef.current !== null) {
        window.clearTimeout(diagTimerRef.current);
      }
    };
  }, []);

  const handleCopySupportDiagnostics = async () => {
    if (diagCopying) return;
    setDiagCopying(true);
    try {
      const report = await invoke<string>("build_support_diagnostics_report");
      await navigator.clipboard.writeText(report);
      setDiagCopied(true);
      if (diagTimerRef.current !== null) {
        window.clearTimeout(diagTimerRef.current);
      }
      diagTimerRef.current = window.setTimeout(() => {
        setDiagCopied(false);
        diagTimerRef.current = null;
      }, 2600);
    } catch {
      // ignore clipboard errors
    } finally {
      setDiagCopying(false);
    }
  };

  return (
    <div key="tab-about" className="flex-1 overflow-y-auto p-3.5 space-y-3.5 animate-tab-enter">
      {/* Header + Top Update Actions */}
      <div className="space-y-1">
        <h2 className="text-[16px] font-bold text-white flex items-center gap-2 tracking-tight">
          <Info className={`w-5 h-5 shrink-0 ${currentTheme.styles.accentText}`} />
          <span>О программе NeuroVeil VPN</span>
        </h2>
        <div className="flex items-center justify-between gap-2.5">
          <p className="text-[11px] text-slate-400 leading-snug flex-1 min-w-0">
            Архитектура безопасности, протоколы защиты соединения, перехват трафика и центр обновлений
          </p>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              disabled={checkingUpdate || installingUpdate}
              onClick={() => onCheckUpdate(false)}
              title="Проверить обновления"
              className="h-8 px-2.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-[11px] font-semibold text-white transition flex items-center gap-1.5 cursor-pointer shadow-sm shadow-cyan-600/20 keep-white whitespace-nowrap"
            >
              <RefreshCw className={`w-3.5 h-3.5 shrink-0 ${checkingUpdate ? "animate-spin" : ""}`} />
              <span>{checkingUpdate ? "Проверка..." : "Обновления"}</span>
            </button>
            {updateInfo?.has_update && (
              <button
                type="button"
                disabled={installingUpdate}
                onClick={onInstallUpdate}
                title={`Обновить до v${updateInfo.latest_version}`}
                className="h-8 px-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-[11px] font-bold text-white transition flex items-center gap-1 cursor-pointer shadow-sm shadow-emerald-600/25 keep-white whitespace-nowrap"
              >
                <Download className={`w-3.5 h-3.5 shrink-0 ${installingUpdate ? "animate-bounce" : ""}`} />
                <span>{installingUpdate ? "..." : `v${updateInfo.latest_version}`}</span>
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Brand Hero Banner */}
      <div className="p-4 rounded-2xl nv-vps-card relative overflow-hidden">
        <div className="flex flex-col md:flex-row items-center gap-3.5 relative z-10">
          <div className="w-20 h-20 rounded-2xl overflow-hidden bg-[#0c1220] p-1.5 flex items-center justify-center shadow-lg shadow-cyan-500/15 shrink-0">
            <img
              src={appIconLogo}
              alt="NeuroVeil VPN"
              className="w-full h-full object-cover rounded-xl pointer-events-none"
            />
          </div>
          <div className="text-center md:text-left flex-1 min-w-0">
            <div className="flex items-center justify-center md:justify-start gap-1.5 flex-wrap">
              <h3 className="text-lg font-bold text-white tracking-tight mr-1">NeuroVeil VPN Client</h3>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-emerald-500/16 text-emerald-300 font-semibold">
                Stable v{appVersion}
              </span>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-cyan-500/14 text-cyan-300 font-mono">
                sing-box-lx 1.14+
              </span>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-teal-500/14 text-teal-300 font-mono">
                WinpkFilter
              </span>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-emerald-500/14 text-emerald-300 font-mono">
                Veil Hybrid
              </span>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-fuchsia-500/14 text-fuchsia-300 font-mono">
                Obscure Stealth
              </span>
              <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-violet-500/14 text-violet-300 font-mono">
                Hydra v2
              </span>
            </div>
            <p className="text-xs text-slate-300 mt-2 leading-relaxed">
              NeuroVeil VPN — защищённый клиент нового поколения для Windows и Android. Поддерживает 8 актуальных протоколов — включая фирменные <b>Veil Hybrid</b> (QUIC/H3 BBR + авто-фоллбэк TLS/H2), <b>Obscure Stealth</b> (TLS/H2 + Split-HTTP &lt;10 КБ + CDN/Relay), многопортовый <b>Enigma v2 «Hydra»</b> и гибрид <b>AWG + VLESS Reality</b> — три режима перехвата на Windows (<b>WinpkFilter</b>, <b>WinTun mixed</b> и <b>System Proxy</b>), автодеплой VPS в 1 клик с <b>UFW</b>, защитой от утечек RU, TOFU-пиннингом SSH и фоновыми обновлениями.
            </p>
          </div>
        </div>
      </div>

      {/* Key Client Capabilities & Functional Modules */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-3">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
            <Zap className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
          </div>
          <h3 className="text-sm font-bold text-white">Актуальный функционал и возможности клиента</h3>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-teal-400 font-bold text-xs">
              <Layers className="w-3.5 h-3.5 text-teal-400 shrink-0" />
              Встроенный движок WinpkFilter
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Нативный Rust-движок поверх драйвера <code>\\.\NDISRD</code>: в VPN идут только выбранные <code>.exe</code> (TCP + UDP), остальные программы и игры работают напрямую в ядре Windows. Официальный MSI скачивается в фоне.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-emerald-400 font-bold text-xs">
              <RefreshCw className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
              Ротация портов
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Динамическая смена портов для <b>Hydra v2</b>, циклический перебор <code>ListenPort</code> и пула <code>20000:65000</code> для <b>Amnezia 3.1</b> с контролем рукопожатия в реальном времени.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-cyan-400 font-bold text-xs">
              <Server className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
              Автодеплой VPS, SSH-защита и RU-блок
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Деплой напрямую или через активный VPN, <b>UFW</b>, блокировка RU на уровне ядра (<code>ipset</code> + <code>iptables</code> + <code>--block-ru</code> в Veil/Obscure), <b>DPAPI</b> для ключей, <b>TOFU-пиннинг</b>, отключение <code>qemu-guest-agent</code>, аудит входов и щадящий Live-мониторинг (1 SSH-сессия, раз в 12с).
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-indigo-400 font-bold text-xs">
              <Bookmark className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
              Раздельное туннелирование и Пресеты
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Режимы «Только выбранное через VPN» / «Весь трафик через VPN», умный <code>sniff</code> по необходимости, автосохранение правил и обновление списков программ, доменов и IP «на лету».
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-purple-400 font-bold text-xs">
              <Smartphone className="w-3.5 h-3.5 text-purple-400 shrink-0" />
              Проверка ключей, QR-сканер и экспорт
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              3-шаговая проверка ключей при импорте, выпуск персональных и мультипротокольных ключей (IPv4 / IPv6), QR-сканер на Android и экспорт готовых <code>.conf</code>, <code>.nvkey</code> и <code>.json</code>.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-amber-400 font-bold text-xs">
              <ShieldCheck className="w-3.5 h-3.5 text-amber-400 shrink-0" />
              Фрагментация, Speedtest и детектор VPN
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Фрагментация TCP/TLS ClientHello, тест скорости и задержек с историей, предупреждение о запущенных сторонних VPN-клиентах и стабильное Android-ядро <code>libbox</code>.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-rose-400 font-bold text-xs">
              <ShieldAlert className="w-3.5 h-3.5 text-rose-400 shrink-0" />
              Kill Switch, DoH, IPv6 Shield и Бэкап
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Аварийная блокировка трафика при обрыве туннеля, Cloudflare DoH (<code>1.1.1.1</code>), защита от утечек IPv6, строгий CSP, резервное копирование и настройка масштаба окна на ПК.
            </p>
          </div>
        </div>
      </div>

      {/* Architecture & Tech Specs Details */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-3">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
            <Cpu className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
          </div>
          <h3 className="text-sm font-bold text-white">Технологический стек и поддерживаемые протоколы (8 режимов)</h3>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-emerald-300 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-emerald-400 shrink-0" />
              Veil Hybrid (QUIC/H3 • Авто-H2)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Фирменный гибридный транспорт на базе QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) с мгновенным фоллбэком в TLS 1.3 HTTP/2, Anti-TLS-in-TLS паддингом и HTTPS-фасадом.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-purple-300 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-purple-400 shrink-0" />
              Obscure Stealth (TLS 1.3 • H2/Split-HTTP)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Защищённый TCP-протокол: TLS 1.3 HTTP/2 или Split-HTTP (&lt;10 КБ POST + GET), умный паддинг, поддержка CDN/Relay и HTTPS.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-violet-300 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-violet-400 shrink-0" />
              Enigma v2 «Hydra» (Multi-Port • .nvkey)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Флагманский протокол с пулом параллельных TLS/HTTP2-соединений, мгновенной ротацией портов (443, 8443, 2053, 2083, 2087, 2096), поддержкой HTTP Relay и низким пингом на ПК и Android.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-fuchsia-400 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-fuchsia-400 shrink-0" />
              Гибрид AWG + Reality (Спецпротокол)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Двухслойная инкапсуляция (<code>detour</code>): рукопожатие и датаграммы AmneziaWG / WireGuard упаковываются внутрь TLS 1.3 соединения VLESS Reality (TCP порт 443, <code>xtls-rprx-vision</code> + <code>xudp</code>).
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-emerald-400 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-emerald-400 shrink-0" />
              Amnezia 3.1 & WireGuard
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Шифрование заголовков ChaCha20 (HPK), 32-битная рандомизация <code>H1–H4</code>, сдвиги <code>S1–S4</code>, мусорные пакеты <code>Jc</code> и классический высокоскоростной WireGuard.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-cyan-400 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-cyan-400 shrink-0" />
              VLESS Reality (Vision)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Нативная TLS 1.3 верификация с профилем браузера Chrome uTLS, защитой от активного зондирования и высокой производительностью без покупки собственного домена.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-purple-400 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-purple-400 shrink-0" />
              Hysteria 2 (Salamander)
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              Ультраскоростной UDP QUIC-протокол с обфускацией заголовков Salamander, контролем перегрузок Brutal/BBR и Port Hopping (20000–65000 + порт 53) для каналов с потерями.
            </p>
          </div>

          <div className="p-3.5 rounded-xl nv-stats-strip space-y-1.5">
            <div className="flex items-center gap-2 text-teal-400 font-bold text-xs">
              <span className="w-2 h-2 rounded-full bg-teal-400 shrink-0" />
              {isMobilePlatform ? "Android VpnService & libbox" : "WinTun L3, WinpkFilter & Proxy"}
            </div>
            <p className="text-[11px] text-slate-300 leading-relaxed">
              {isMobilePlatform ? (
                <>
                  Нативный системный TUN-интерфейс <code>Android VpnService</code> на базе встроенного ядра <code>libbox</code> (sing-box) с маршрутизацией по приложениям, доменам и IP.
                </>
              ) : (
                <>
                  Три режима перехвата трафика: <b>WinpkFilter</b> (<code>\\.\NDISRD</code>, встроенный Rust-движок для выбранных программ), <b>WinTun L3</b> (стек <code>mixed</code>: TCP через ядро Windows, UDP через gVisor) и <b>System Proxy</b>.
                </>
              )}
            </p>
          </div>
        </div>
      </div>

      {/* Developer Card (MoDiE Software) */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-3.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-3.5">
            <div className="w-14 h-14 rounded-2xl overflow-hidden bg-[#141414] shadow-md shadow-blue-500/15 shrink-0 flex items-center justify-center">
              <img
                src={modieSoftwareLogo}
                alt="MoDiE Software"
                className="w-full h-full object-cover pointer-events-none"
              />
            </div>
            <div>
              <div className="flex items-center gap-2 flex-wrap">
                <h3 className="text-[15px] font-bold text-white">Разработчик: MoDiE Software</h3>
                <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-blue-500/16 text-blue-300 font-semibold">
                  Software Studio & System Architecture
                </span>
              </div>
              <p className="text-[11.5px] text-slate-400 mt-0.5">
                Разработка архитектуры клиента, сетевых протоколов и интерфейса NeuroVeil VPN
              </p>
            </div>
          </div>
        </div>

        <div className="p-3.5 rounded-xl nv-stats-strip flex flex-col md:flex-row items-center justify-between gap-3.5">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-[#5865F2]/16 flex items-center justify-center text-[#5865F2] shrink-0">
              <MessageSquare className="w-5 h-5" />
            </div>
            <div>
              <div className="text-xs font-bold text-white">Discord сообщество проекта</div>
              <div className="text-[11px] text-slate-400">
                Обсуждение релизов, помощь с настройкой собственных VPS и обратная связь с разработчиком
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 w-full md:w-auto shrink-0">
            <button
              type="button"
              disabled={diagCopying}
              onClick={() => void handleCopySupportDiagnostics()}
              title={
                language === "en"
                  ? "Copy redacted diagnostics report (version, mode, routing & last 50 log lines) for support"
                  : "Скопировать безопасный отчёт диагностики (версия, режим, маршрутизация и последние 50 строк лога без ключей и IP) для тикета в поддержке"
              }
              className={`w-full md:w-auto h-8 px-3.5 rounded-xl text-xs font-semibold transition flex items-center justify-center gap-1.5 cursor-pointer whitespace-nowrap ${
                diagCopied
                  ? "bg-emerald-600 text-white keep-white shadow-sm shadow-emerald-600/25"
                  : "nv-tonal-btn text-cyan-300 hover:text-cyan-200"
              }`}
            >
              {diagCopied ? (
                <>
                  <Check className="w-3.5 h-3.5 shrink-0" />
                  <span>{language === "en" ? "Report Copied!" : "Отчёт скопирован!"}</span>
                </>
              ) : (
                <>
                  <ClipboardCheck className="w-3.5 h-3.5 shrink-0" />
                  <span>
                    {diagCopying
                      ? language === "en"
                        ? "Collecting..."
                        : "Сбор..."
                      : language === "en"
                      ? "Support Diagnostics"
                      : "Диагностика для поддержки"}
                  </span>
                </>
              )}
            </button>
            <button
              type="button"
              onClick={() => onOpenExternalUrl("https://discord.gg/A2yFtWwXnu")}
              title="https://discord.gg/A2yFtWwXnu"
              className="w-full md:w-auto h-8 px-4 rounded-xl bg-[#5865F2] hover:bg-[#4752C4] text-white font-semibold text-xs transition shadow-sm shadow-[#5865F2]/25 flex items-center justify-center gap-1.5 cursor-pointer keep-white whitespace-nowrap"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              Discord Сообщество
            </button>
          </div>
        </div>
      </div>

      {/* Documentation & Privacy Policy Section (RU / EN) */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-2.5">
        {/* Interactive Onboarding Tour */}
        <div className="p-3 rounded-xl nv-stats-strip flex flex-col gap-2.5">
          <div className="flex items-start gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-amber-500/14 flex items-center justify-center shrink-0 mt-0.5">
              <Sparkles className="w-4 h-4 text-amber-400" />
            </div>
            <div className="min-w-0 flex-1">
              <h3 className="text-xs font-bold text-white leading-tight">
                {language === "en" ? "Interactive Tutorial" : "Обучение"}
              </h3>
              <p className="text-[11px] text-slate-400 mt-1 leading-relaxed">
                {language === "en"
                  ? "Step-by-step guided spotlight walkthrough with arrows across all key sections"
                  : "Пошаговое руководство со стрелками и подсветкой основных возможностей клиента"}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2 pl-10">
            <button
              type="button"
              onClick={onStartOnboardingTour}
              className="h-8 px-3.5 rounded-xl bg-gradient-to-r from-cyan-600 to-sky-600 hover:from-cyan-500 hover:to-sky-500 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition shadow-sm shadow-cyan-600/20 keep-white whitespace-nowrap"
            >
              <Sparkles className="w-3.5 h-3.5 shrink-0" />
              <span>{language === "en" ? "Start Guide" : "Обучение"}</span>
            </button>
          </div>
        </div>

        {/* Architecture & How It Works */}
        <div className="p-3 rounded-xl nv-stats-strip flex flex-col gap-2.5">
          <div className="flex items-start gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-cyan-500/14 flex items-center justify-center shrink-0 mt-0.5">
              <FileText className="w-4 h-4 text-cyan-400" />
            </div>
            <div className="min-w-0 flex-1">
              <h3 className="text-xs font-bold text-white leading-tight">
                {language === "en" ? "How It Works & Technologies" : "Описание работы и технологии"}
              </h3>
              <p className="text-[11px] text-slate-400 mt-1 leading-relaxed">
                {language === "en"
                  ? "Architecture, 8 protocols, WinpkFilter/TUN engines, Split Tunneling & security"
                  : "Архитектура, 8 протоколов, движки WinpkFilter/TUN, маршрутизация и безопасность"}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2 pl-10">
            <button
              type="button"
              onClick={() => onOpenArchitectureDoc("ru")}
              className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-cyan-300 hover:text-cyan-200 flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
            >
              <FileText className="w-3.5 h-3.5 shrink-0" />
              <span>{language === "en" ? "Read (RU)" : "Ознакомиться (RU)"}</span>
            </button>
            <button
              type="button"
              onClick={() => onOpenArchitectureDoc("en")}
              className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 hover:text-white flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
            >
              <span>EN</span>
            </button>
          </div>
        </div>

        {/* Privacy Policy */}
        <div className="p-3 rounded-xl nv-stats-strip flex flex-col gap-2.5">
          <div className="flex items-start gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-emerald-500/14 flex items-center justify-center shrink-0 mt-0.5">
              <ShieldCheck className="w-4 h-4 text-emerald-400" />
            </div>
            <div className="min-w-0 flex-1">
              <h3 className="text-xs font-bold text-white leading-tight">
                {language === "en" ? "Privacy Policy" : "Политика конфиденциальности"}
              </h3>
              <p className="text-[11px] text-slate-400 mt-1 leading-relaxed">
                {language === "en"
                  ? "No-Logs policy, local-first storage, DPAPI encryption & system permissions"
                  : "Принцип No-Logs, локальное хранение, DPAPI-шифрование и системные разрешения"}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2 pl-10">
            <button
              type="button"
              onClick={() => onOpenPrivacyPolicy("ru")}
              className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-emerald-300 hover:text-emerald-200 flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
            >
              <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
              <span>{language === "en" ? "Read (RU)" : "Ознакомиться (RU)"}</span>
            </button>
            <button
              type="button"
              onClick={() => onOpenPrivacyPolicy("en")}
              className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 hover:text-white flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
            >
              <span>EN</span>
            </button>
          </div>
        </div>
      </div>

      {/* Updates Section */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
              <RefreshCw
                className={`w-4 h-4 ${currentTheme.styles.accentText} ${
                  checkingUpdate || installingUpdate ? "animate-spin" : ""
                }`}
              />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">Центр обновлений приложения</h3>
              <p className="text-[11px] text-slate-400">
                Автопроверка при запуске и каждые 3 часа • установка новых версий в 1 клик
              </p>
            </div>
          </div>
          {updateInfo?.has_update ? (
            <span className="text-[11px] px-2.5 py-1 rounded-full bg-amber-500/16 text-amber-300 font-semibold flex items-center gap-1.5">
              <Sparkles className="w-3.5 h-3.5 text-amber-400" />
              Доступно обновление v{updateInfo.latest_version}
            </span>
          ) : (
            <span className="text-[11px] px-2.5 py-1 rounded-full bg-emerald-500/15 text-emerald-300 font-medium flex items-center gap-1.5">
              <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
              Актуальная версия v{appVersion}
            </span>
          )}
        </div>

        <div className="p-3.5 rounded-xl nv-stats-strip flex flex-col md:flex-row md:items-center justify-between gap-3">
          <div className="space-y-0.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-xs font-bold text-white">
                NeuroVeil VPN v{updateInfo?.current_version || appVersion} (Build {appBuild})
              </span>
            </div>
            <div className="text-[11px] text-slate-400">
              Канал: Основной релиз (Stable)
              {lastUpdateCheck ? ` • Проверено в ${lastUpdateCheck}` : ""}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={checkingUpdate || installingUpdate}
              onClick={() => onCheckUpdate(false)}
              className="h-8 px-3.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-xs font-semibold text-white transition flex items-center gap-1.5 cursor-pointer shadow-sm shadow-cyan-600/20 keep-white"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
              {checkingUpdate ? "Проверка обновлений..." : "Проверить обновления"}
            </button>

            {updateInfo?.has_update && (
              <button
                type="button"
                disabled={installingUpdate}
                onClick={onInstallUpdate}
                className="h-8 px-3.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-bold text-white transition flex items-center gap-1.5 cursor-pointer shadow-sm shadow-emerald-600/25 keep-white"
              >
                <Download className={`w-3.5 h-3.5 ${installingUpdate ? "animate-bounce" : ""}`} />
                {installingUpdate
                  ? "Загрузка и установка..."
                  : `Обновить до v${updateInfo.latest_version}`}
              </button>
            )}
          </div>
        </div>

        {/* Update Preferences Toggles */}
        <div className="grid grid-cols-1 gap-1.5">
          <div
            onClick={() =>
              onUpdateSystemSettings({
                autoCheckUpdates: !autoCheckUpdates,
                ...(autoCheckUpdates ? { autoInstallUpdates: false } : {}),
              })
            }
            className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
          >
            <div className="min-w-0 pr-1">
              <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                {language === "en" ? "Automatic update check" : "Автопроверка обновлений"}
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                {language === "en"
                  ? "Check for updates at startup and every 3 hours (disable for manual checks only)"
                  : "Проверять обновления при запуске и каждые 3 часа (отключите для ручной проверки)"}
              </div>
            </div>
            <div
              className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                autoCheckUpdates ? "theme-toggle-on" : "nv-toggle-track"
              }`}
            >
              <div
                className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                  autoCheckUpdates ? "translate-x-4" : "translate-x-0"
                }`}
              />
            </div>
          </div>

          <div
            onClick={() =>
              onUpdateSystemSettings({
                autoInstallUpdates: !autoInstallUpdates,
                ...(!autoInstallUpdates && !autoCheckUpdates ? { autoCheckUpdates: true } : {}),
              })
            }
            className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
          >
            <div className="min-w-0 pr-1">
              <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                {language === "en" ? "Auto-update" : "Автообновление"}
              </div>
              <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                {language === "en"
                  ? "Automatically download and install new releases when detected"
                  : "Автоматически скачивать и устанавливать новые версии при обнаружении"}
              </div>
            </div>
            <div
              className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                autoInstallUpdates ? "theme-toggle-on" : "nv-toggle-track"
              }`}
            >
              <div
                className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                  autoInstallUpdates ? "translate-x-4" : "translate-x-0"
                }`}
              />
            </div>
          </div>
        </div>

        {updateInfo && (
          <div className="p-3.5 rounded-xl nv-stats-strip space-y-2.5">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/6 pb-2">
              <div className="flex items-center gap-2 flex-wrap">
                <span className="text-xs font-bold text-white">
                  {updateInfo.release_name || `NeuroVeil VPN v${updateInfo.latest_version}`}
                </span>
                <span className="text-[10px] px-2 py-0.5 rounded-md nv-vps-chip font-mono">
                  v{updateInfo.latest_version}
                </span>
                {updateInfo.asset_name ? (
                  <span className="text-[10px] text-cyan-300 font-mono">
                    • {updateInfo.asset_name}
                  </span>
                ) : null}
                {updateInfo.asset_size ? (
                  <span className="text-[10px] text-slate-400">
                    • {formatBytes(updateInfo.asset_size)}
                  </span>
                ) : null}
              </div>
              <div className="flex items-center gap-2">
                {!updateInfo.has_update && updateInfo.download_url && (
                  <button
                    type="button"
                    disabled={installingUpdate}
                    onClick={onInstallUpdate}
                    className="h-7 text-[11px] px-2.5 rounded-lg nv-tonal-btn text-slate-200 flex items-center gap-1 cursor-pointer"
                    title="Скачать заново и переустановить актуальную сборку"
                  >
                    <Download className="w-3 h-3 text-cyan-400" />
                    {installingUpdate ? "Установка..." : "Переустановить сборку"}
                  </button>
                )}
              </div>
            </div>
            <div className="text-[11px] text-slate-300 whitespace-pre-wrap leading-relaxed max-h-40 overflow-y-auto pr-1">
              {updateInfo.release_notes}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
