import React from "react";
import { Language, Translations } from "../locales";
import { THEMES, Theme } from "../themes";
import { RoutingConfig, VpnProfile, VpnStatus, WinpkFilterDownloadProgress, WinpkFilterStatus } from "../types";
import { APP_BUILD, APP_VERSION } from "../utils/formatters";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Check, CheckCircle2, Cpu, Download, Globe, Languages, Minus, Monitor, Palette, Plus, RefreshCw, RotateCcw, Save, Settings, ShieldAlert, ShieldCheck, Sliders, Terminal, Upload, XCircle, Zap } from "lucide-react";

export interface SettingsTabProps {
  autoCheckUpdates: boolean;
  autoConnect: boolean;
  autoInstallUpdates: boolean;
  autostart: boolean;
  backupBusy: "idle" | "export" | "import";
  batteryOptIgnored: boolean;
  checkWinpkFilterStatus: (silent?: boolean) => Promise<void>;
  closeToTray: boolean;
  confirmFactoryReset: boolean;
  currentTheme: Theme;
  downloadingCore: boolean;
  effectiveThemeId: string;
  handleDownloadCore: () => Promise<void>;
  handleDownloadWinpkFilter: () => Promise<void>;
  handleExportBackup: () => Promise<void>;
  handleFactoryReset: () => Promise<void>;
  handleImportBackup: () => Promise<void>;
  handleOpenExternalUrl: (url: string) => Promise<void>;
  handleQuickSwitchMode: (newMode: "tun" | "system_proxy" | "winpkfilter") => Promise<void>;
  handleSelectTheme: (themeId: string) => void;
  handleSetWindowScale: (nextScale: number) => Promise<void>;
  handleToggleBlockIpv6: () => Promise<void>;
  handleToggleKillSwitch: () => Promise<void>;
  handleToggleTlsFragment: () => Promise<void>;
  handleUpdateSystemSettings: (updates: Partial<{ autostart: boolean; startMinimized: boolean; closeToTray: boolean; autoConnect: boolean; killExternalVpnOnConnect: boolean; autoCheckUpdates: boolean; autoInstallUpdates: boolean; language: Language; }>) => Promise<void>;
  handleUpdateTunSetting: (patch: Partial<Pick<RoutingConfig, "tun_stack" | "tun_mtu" | "udp_timeout_secs">>, noticeMsg: string) => Promise<void>;
  isLightTheme: boolean;
  isMobilePlatform: boolean;
  killExternalVpnOnConnect: boolean;
  language: "ru" | "en";
  mobileAutoTheme: boolean;
  openPopupWindow: (mode: string, profileId?: string | null, submode?: string | null) => Promise<void>;
  profiles: VpnProfile[];
  resetBusy: boolean;
  routing: RoutingConfig;
  setBatteryOptIgnored: (value: React.SetStateAction<boolean>) => void;
  setConfirmFactoryReset: (value: React.SetStateAction<boolean>) => void;
  setSettingsCategory: (value: React.SetStateAction<"system" | "all" | "network" | "security" | "appearance" | "core">) => void;
  settingsCategory: "system" | "all" | "network" | "security" | "appearance" | "core";
  showNotice: (type: "success" | "error" | "info", text: string) => void;
  startMinimized: boolean;
  status: VpnStatus;
  t: Translations;
  windowScale: number;
  winpkChecking: boolean;
  winpkDownloading: boolean;
  winpkProgress: WinpkFilterDownloadProgress | null;
  winpkStatus: WinpkFilterStatus | null;
}

export const SettingsTab: React.FC<SettingsTabProps> = React.memo(({
  autoCheckUpdates,
  autoConnect,
  autoInstallUpdates,
  autostart,
  backupBusy,
  batteryOptIgnored,
  checkWinpkFilterStatus,
  closeToTray,
  confirmFactoryReset,
  currentTheme,
  downloadingCore,
  effectiveThemeId,
  handleDownloadCore,
  handleDownloadWinpkFilter,
  handleExportBackup,
  handleFactoryReset,
  handleImportBackup,
  handleOpenExternalUrl,
  handleQuickSwitchMode,
  handleSelectTheme,
  handleSetWindowScale,
  handleToggleBlockIpv6,
  handleToggleKillSwitch,
  handleToggleTlsFragment,
  handleUpdateSystemSettings,
  handleUpdateTunSetting,
  isLightTheme,
  isMobilePlatform,
  killExternalVpnOnConnect,
  language,
  mobileAutoTheme,
  openPopupWindow,
  profiles,
  resetBusy,
  routing,
  setBatteryOptIgnored,
  setConfirmFactoryReset,
  setSettingsCategory,
  settingsCategory,
  showNotice,
  startMinimized,
  status,
  t,
  windowScale,
  winpkChecking,
  winpkDownloading,
  winpkProgress,
  winpkStatus,
}) => {
  return (
          <div key="tab-settings" className="flex-1 overflow-y-auto p-3.5 space-y-3.5 animate-tab-enter">
            {/* Header */}
            <div>
              <h2 className="text-[15px] font-bold text-white flex items-center gap-2 tracking-tight">
                <Settings className={`w-4.5 h-4.5 ${currentTheme.styles.accentText}`} />
                {t.settingsTitle}
              </h2>
              <p className="text-[11px] text-slate-400 mt-0.5">{t.settingsSubtitle}</p>
            </div>

            {/* Category Filter Bar */}
            <div className="nv-stats-strip p-1.5 rounded-xl flex flex-wrap gap-1.5">
              {(
                [
                  {
                    id: "all",
                    label: language === "en" ? "All" : "Все",
                    Icon: Sliders,
                  },
                  {
                    id: "network",
                    label: language === "en" ? "Network" : "Сеть",
                    Icon: Globe,
                  },
                  {
                    id: "security",
                    label: language === "en" ? "Security" : "Безопасность",
                    Icon: ShieldAlert,
                  },
                  {
                    id: "system",
                    label: language === "en" ? "System" : "Система",
                    Icon: Monitor,
                  },
                  {
                    id: "appearance",
                    label: language === "en" ? "Appearance" : "Оформление",
                    Icon: Palette,
                  },
                  {
                    id: "core",
                    label: language === "en" ? "Core & Data" : "Ядро и данные",
                    Icon: Cpu,
                  },
                ] as const
              ).map(({ id, label, Icon }) => {
                const active = settingsCategory === id;
                return (
                  <button
                    key={id}
                    type="button"
                    onClick={() => setSettingsCategory(id)}
                    className={`px-2.5 py-1.5 rounded-lg text-[10.5px] font-semibold inline-flex items-center gap-1.5 cursor-pointer transition-all nv-preset-chip ${
                      active ? "is-active" : ""
                    }`}
                  >
                    <Icon className="w-3.5 h-3.5 shrink-0" />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>

            {/* NETWORK OPERATING MODE SECTION */}
            {(settingsCategory === "all" || settingsCategory === "network") &&
              (isMobilePlatform ? (
              <div data-tour="network-mode" className="p-3 rounded-2xl nv-vps-card space-y-1.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <div className="w-7 h-7 rounded-lg bg-cyan-500/12 flex items-center justify-center shrink-0">
                      <Globe className={`w-3.5 h-3.5 ${currentTheme.styles.accentText}`} />
                    </div>
                    <div>
                      <h3 className="text-xs font-bold text-white">Режим работы сети</h3>
                      <p className="text-[10px] text-slate-400">
                        Системный VpnService (Layer-3 TUN через libbox)
                      </p>
                    </div>
                  </div>
                  <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 font-semibold font-mono">
                    Android TUN
                  </span>
                </div>
                <p className="text-[10.5px] text-slate-400 leading-snug">
                  На Android трафик выбранных приложений и доменов перехватывается через системный VpnService без root-прав.
                </p>
              </div>
            ) : (
              <div data-tour="network-mode" className="p-3 rounded-2xl nv-vps-card space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <div className="w-7 h-7 rounded-lg bg-cyan-500/12 flex items-center justify-center shrink-0">
                      <Globe className={`w-3.5 h-3.5 ${currentTheme.styles.accentText}`} />
                    </div>
                    <div>
                      <h3 className="text-xs font-bold text-white">Режим работы сети</h3>
                      <p className="text-[10px] text-slate-400">
                        Способ перехвата сетевого трафика в Windows
                      </p>
                    </div>
                  </div>
                  <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 font-semibold font-mono">
                    {routing.mode === "tun"
                      ? "TUN-режим"
                      : routing.mode === "winpkfilter"
                        ? "WinpkFilter"
                        : "System Proxy"}
                  </span>
                </div>

                <div className="nv-stats-strip p-1 rounded-xl grid grid-cols-3 gap-1">
                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("system_proxy")}
                    title="System Proxy — без прав админа (браузеры, мессенджеры)"
                    className={`routing-segment-btn px-2 py-1.5 rounded-lg text-left flex flex-col justify-start transition-all cursor-pointer min-w-0 ${
                      routing.mode === "system_proxy" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 mb-0.5 w-full">
                      <span className="text-[10px] font-bold leading-tight truncate">System Proxy</span>
                      <Globe className={`w-3 h-3 shrink-0 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[9px] opacity-75 leading-snug">
                      Без прав админа (браузеры, чаты).
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("winpkfilter")}
                    title="WinpkFilter — по процессам, остальные идут напрямую"
                    className={`routing-segment-btn px-2 py-1.5 rounded-lg text-left flex flex-col justify-start transition-all cursor-pointer min-w-0 ${
                      routing.mode === "winpkfilter" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 mb-0.5 w-full">
                      <span className="text-[10px] font-bold leading-tight truncate">WinpkFilter</span>
                      <Cpu className={`w-3 h-3 shrink-0 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[9px] opacity-75 leading-snug">
                      По процессам, остальные напрямую.
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("tun")}
                    title="TUN-режим — весь трафик ПК, включая игры и любые программы"
                    className={`routing-segment-btn px-2 py-1.5 rounded-lg text-left flex flex-col justify-start transition-all cursor-pointer min-w-0 ${
                      routing.mode === "tun" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 mb-0.5 w-full">
                      <span className="text-[10px] font-bold leading-tight truncate">TUN-режим</span>
                      <Zap className={`w-3 h-3 shrink-0 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[9px] opacity-75 leading-snug">
                      Весь трафик ПК и все игры.
                    </p>
                  </button>
                </div>

                {routing.mode === "winpkfilter" && (
                  <div className="pt-3 mt-1 border-t border-white/6 space-y-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <div className="text-[11.5px] font-bold text-white">
                          Перехват по процессам (WinpkFilter · встроенный Rust-движок)
                        </div>
                        <div className="text-[10px] text-slate-400">
                          Без ProxiFyre и без Wintun: исходящие пакеты выбранных приложений идут в SOCKS5, входящие остальных — напрямую в ядре
                        </div>
                      </div>
                      <span
                        className={`text-[9.5px] font-mono px-2.5 py-0.5 rounded-full font-semibold ${
                          winpkStatus?.ready
                            ? "bg-emerald-500/14 text-emerald-300"
                            : "bg-amber-500/15 text-amber-300"
                        }`}
                      >
                        {winpkChecking
                          ? "Проверка..."
                          : winpkStatus?.ready
                            ? "Готов"
                            : "Нужен драйвер"}
                      </span>
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                      <div className="p-2.5 rounded-xl nv-stats-strip flex items-center justify-between gap-2">
                        <span className="text-[10.5px] text-slate-300">Драйвер ndisrd</span>
                        {winpkStatus?.driver_installed ? (
                          <span className="inline-flex items-center gap-1 text-[10px] font-semibold text-emerald-300">
                            <CheckCircle2 className="w-3.5 h-3.5" />
                            {winpkStatus.driver_running ? "Активен" : "Установлен"}
                          </span>
                        ) : (
                          <span className="inline-flex items-center gap-1 text-[10px] font-semibold text-amber-300">
                            <XCircle className="w-3.5 h-3.5" />
                            Не найден
                          </span>
                        )}
                      </div>

                      <div className="p-2.5 rounded-xl nv-stats-strip flex items-center justify-between gap-2">
                        <span className="text-[10.5px] text-slate-300">Движок</span>
                        <span className="inline-flex items-center gap-1 text-[10px] font-semibold text-emerald-300">
                          <CheckCircle2 className="w-3.5 h-3.5" />
                          Встроенный Rust
                        </span>
                      </div>

                      <div className="p-2.5 rounded-xl nv-stats-strip flex items-center justify-between gap-2">
                        <span className="text-[10.5px] text-slate-300">Приложений в VPN</span>
                        <span
                          className={`text-[10.5px] font-mono font-bold ${
                            (routing.proxy_processes?.length ?? 0) > 0
                              ? "text-cyan-300"
                              : "text-amber-300"
                          }`}
                        >
                          {routing.proxy_processes?.length ?? 0}
                        </span>
                      </div>
                    </div>

                    {winpkStatus?.message && (
                      <div className="text-[10.5px] text-slate-300 leading-relaxed">
                        {winpkStatus.message}
                      </div>
                    )}

                    {(routing.proxy_processes?.length ?? 0) === 0 && (
                      <div className="flex items-start gap-2 p-2.5 rounded-xl bg-amber-500/10 border border-amber-400/20 text-[10.5px] text-amber-200 leading-relaxed">
                        <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5 text-amber-300" />
                        <span>
                          Список приложений пуст. В режиме WinpkFilter перехватываются только программы из списка «Через VPN (Процессы)» в разделе Маршрутизация / Предустановки.
                        </span>
                      </div>
                    )}

                    <div className="flex flex-wrap items-center gap-2 pt-0.5">
                      <button
                        type="button"
                        onClick={() => void checkWinpkFilterStatus(false)}
                        disabled={winpkChecking}
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg nv-stats-strip text-[10.5px] font-semibold text-white hover:bg-white/10 transition-colors cursor-pointer"
                      >
                        <RefreshCw className={`w-3.5 h-3.5 ${winpkChecking ? "animate-spin" : ""}`} />
                        Проверить
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDownloadWinpkFilter()}
                        disabled={winpkDownloading}
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-cyan-500/15 text-cyan-200 text-[10.5px] font-semibold hover:bg-cyan-500/25 disabled:opacity-60 transition-colors cursor-pointer"
                      >
                        <RefreshCw className={`w-3.5 h-3.5 ${winpkDownloading ? "animate-spin" : ""}`} />
                        {winpkDownloading
                          ? "Загрузка..."
                          : winpkStatus?.driver_installed
                            ? "Обновить WinpkFilter"
                            : "Скачать и установить WinpkFilter"}
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          void handleOpenExternalUrl(
                            "https://github.com/wiresock/ndisapi/releases/latest"
                          )
                        }
                        className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg nv-stats-strip text-[10.5px] font-semibold text-slate-300 hover:bg-white/10 transition-colors cursor-pointer"
                      >
                        GitHub
                      </button>
                    </div>

                    {winpkProgress && (
                      <div className="p-2.5 rounded-xl nv-stats-strip space-y-1.5">
                        <div className="flex items-center justify-between gap-2 text-[10px]">
                          <span
                            className={
                              winpkProgress.phase === "error"
                                ? "text-rose-300"
                                : winpkProgress.phase === "done"
                                  ? "text-emerald-300"
                                  : "text-cyan-200"
                            }
                          >
                            {winpkProgress.message}
                          </span>
                          {winpkProgress.phase === "downloading" && (
                            <span className="font-mono text-slate-300 shrink-0">
                              {winpkProgress.percent}%
                            </span>
                          )}
                        </div>
                        {(winpkProgress.phase === "checking" ||
                          winpkProgress.phase === "downloading" ||
                          winpkProgress.phase === "verifying" ||
                          winpkProgress.phase === "launching") && (
                          <div className="w-full h-1.5 rounded-full bg-white/10 overflow-hidden">
                            <div
                              className="h-full bg-cyan-400 transition-all duration-150"
                              style={{
                                width:
                                  winpkProgress.phase === "checking"
                                    ? "15%"
                                    : `${Math.max(8, winpkProgress.percent)}%`,
                              }}
                            />
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                )}

                {routing.mode === "tun" && (
                  <div className="pt-3 mt-1 border-t border-white/6 space-y-2.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <div className="text-[11.5px] font-bold text-white">
                          Параметры виртуального адаптера (neuroveil-tun)
                        </div>
                        <div className="text-[10px] text-slate-400">
                          Full Cone NAT • Без фрагментации UDP-игр • Обход LAN мимо Wintun
                        </div>
                      </div>
                      <span className="text-[9.5px] font-mono px-2.5 py-0.5 rounded-full bg-emerald-500/14 text-emerald-300 font-semibold">
                        {(routing.tun_stack || "mixed").toUpperCase()} · MTU {routing.tun_mtu || 1500} · UDP {Math.round((routing.udp_timeout_secs || 1200) / 60)}m
                      </span>
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                      {/* TUN Stack */}
                      <div className="p-2.5 rounded-xl nv-stats-strip space-y-2">
                        <div className="text-[10.5px] font-semibold text-slate-300">Стек TUN</div>
                        <div className="grid grid-cols-3 gap-1">
                          {(
                            [
                              { id: "gvisor", label: "gVisor" },
                              { id: "mixed", label: "Mixed" },
                              { id: "system", label: "System" },
                            ] as const
                          ).map((opt) => {
                            const active = (routing.tun_stack || "mixed") === opt.id;
                            return (
                              <button
                                key={opt.id}
                                type="button"
                                onClick={() =>
                                  handleUpdateTunSetting(
                                    { tun_stack: opt.id },
                                    `Стек TUN: ${opt.label}`
                                  )
                                }
                                className={`px-1.5 py-1.5 rounded-lg text-[10px] font-semibold cursor-pointer nv-seg-btn ${
                                  active ? "is-active" : ""
                                }`}
                              >
                                {opt.label}
                              </button>
                            );
                          })}
                        </div>
                        <div className="text-[9.5px] text-slate-400 leading-tight">
                          Mixed (рек.): TCP через ядро Windows, UDP — Full Cone
                        </div>
                      </div>

                      {/* TUN MTU */}
                      <div className="p-2.5 rounded-xl nv-stats-strip space-y-2">
                        <div className="text-[10.5px] font-semibold text-slate-300">MTU адаптера</div>
                        <div className="grid grid-cols-4 gap-1">
                          {[1500, 1400, 1280, 9000].map((mtuVal) => {
                            const active = (routing.tun_mtu || 1500) === mtuVal;
                            return (
                              <button
                                key={mtuVal}
                                type="button"
                                onClick={() =>
                                  handleUpdateTunSetting(
                                    { tun_mtu: mtuVal },
                                    `MTU адаптера: ${mtuVal}`
                                  )
                                }
                                className={`px-1 py-1.5 rounded-lg text-[10px] font-mono font-semibold cursor-pointer nv-seg-btn ${
                                  active ? "is-active" : ""
                                }`}
                              >
                                {mtuVal}
                              </button>
                            );
                          })}
                        </div>
                        <div className="text-[9.5px] text-slate-400 leading-tight">
                          1500 — стандарт Ethernet (не режет UDP-пакеты игр)
                        </div>
                      </div>

                      {/* UDP NAT Timeout */}
                      <div className="p-2.5 rounded-xl nv-stats-strip space-y-2">
                        <div className="text-[10.5px] font-semibold text-slate-300">Таймаут UDP NAT</div>
                        <div className="grid grid-cols-4 gap-1">
                          {[
                            { secs: 300, label: "5м" },
                            { secs: 900, label: "15м" },
                            { secs: 1200, label: "20м" },
                            { secs: 1800, label: "30м" },
                          ].map((opt) => {
                            const active = (routing.udp_timeout_secs || 1200) === opt.secs;
                            return (
                              <button
                                key={opt.secs}
                                type="button"
                                onClick={() =>
                                  handleUpdateTunSetting(
                                    { udp_timeout_secs: opt.secs },
                                    `Таймаут UDP NAT: ${opt.label}`
                                  )
                                }
                                className={`px-1 py-1.5 rounded-lg text-[10px] font-mono font-semibold cursor-pointer nv-seg-btn ${
                                  active ? "is-active" : ""
                                }`}
                              >
                                {opt.label}
                              </button>
                            );
                          })}
                        </div>
                        <div className="text-[9.5px] text-slate-400 leading-tight">
                          20м удерживает сессии игр и голоса в долгих боях
                        </div>
                      </div>
                    </div>
                  </div>
                )}
              </div>
            ))}

            {/* SECURITY & KILL SWITCH SECTION */}
            {(settingsCategory === "all" || settingsCategory === "security") && (
            <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                  <ShieldAlert className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                </div>
                <div>
                  <h3 className="text-xs font-bold text-white">
                    Сетевая безопасность, Kill Switch и защита от утечек
                  </h3>
                  <p className="text-[10px] text-slate-400">
                    Защита от утечек IP, DNS и аварийная блокировка трафика
                  </p>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-1.5 pt-0.5">
                {/* Kill Switch Toggle */}
                <div
                  onClick={handleToggleKillSwitch}
                  className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                >
                  <div className="min-w-0 pr-1">
                    <div className="flex items-center gap-1.5">
                      <span className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        Kill Switch (Аварийная блокировка)
                      </span>
                      <span className="text-[8.5px] px-1.5 py-0.5 rounded-md bg-cyan-500/16 text-cyan-300 font-semibold">
                        PRO
                      </span>
                    </div>
                    <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      {isMobilePlatform
                        ? "Изолирует маршруты и блокирует утечку трафика мимо туннеля при обрыве VPN"
                        : "Блокирует исходящий трафик в Windows при обрыве VPN"}
                    </div>
                  </div>
                  <div
                    className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                      routing.kill_switch
                        ? "theme-toggle-on"
                        : "nv-toggle-track"
                    }`}
                  >
                    <div
                      className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                        routing.kill_switch ? "translate-x-4" : "translate-x-0"
                      }`}
                    />
                  </div>
                </div>

                {/* IPv6 Leak Shield Toggle */}
                <div
                  onClick={handleToggleBlockIpv6}
                  className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                >
                  <div className="min-w-0 pr-1">
                    <div className="flex items-center gap-1.5">
                      <span className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        Блокировка протокола IPv6 (IPv6 Shield)
                      </span>
                    </div>
                    <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      Предотвращает утечку реального IPv6 мимо VPN-туннеля
                    </div>
                  </div>
                  <div
                    className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                      (routing.block_ipv6 ?? true)
                        ? "theme-toggle-on"
                        : "nv-toggle-track"
                    }`}
                  >
                    <div
                      className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                        (routing.block_ipv6 ?? true) ? "translate-x-4" : "translate-x-0"
                      }`}
                    />
                  </div>
                </div>

                {/* TLS ClientHello Splitting Card */}
                <div
                  onClick={() => void handleToggleTlsFragment()}
                  className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                >
                  <div className="min-w-0 pr-1">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        Фрагментация TLS-рукопожатия (ClientHello)
                      </span>
                      <span
                        className={`text-[9px] font-bold px-2 py-0.5 rounded-full ${
                          (routing.tls_fragment ?? true)
                            ? "bg-cyan-500/16 text-cyan-300"
                            : "nv-vps-chip text-slate-400"
                        }`}
                      >
                        {(routing.tls_fragment ?? true) ? "Активно" : "Выкл"}
                      </span>
                    </div>
                    <p className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      Разбивает ClientHello на фрагменты для VLESS Reality и Hysteria 2
                    </p>
                  </div>

                  <div
                    className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                      (routing.tls_fragment ?? true)
                        ? "theme-toggle-on"
                        : "nv-toggle-track"
                    }`}
                  >
                    <div
                      className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                        (routing.tls_fragment ?? true) ? "translate-x-4" : "translate-x-0"
                      }`}
                    />
                  </div>
                </div>
              </div>
            </div>
            )}

            {/* MOBILE QUICK SETTINGS TILE SECTION */}
            {(settingsCategory === "all" || settingsCategory === "system") && isMobilePlatform && (
              <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
                <div className="flex items-center gap-2.5">
                  <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                    <Sliders className={`w-4 h-4 shrink-0 ${currentTheme.styles.accentText}`} />
                  </div>
                  <div>
                    <h3 className="text-xs font-bold text-white">
                      Значок в верхней панели Android
                    </h3>
                    <p className="text-[10px] text-slate-400">
                      Переключатель туннеля вкл/выкл прямо в верхней шторке быстрых настроек
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const res = await invoke<{ status?: string; message?: string }>(
                        "request_add_android_tile"
                      );
                      showNotice(
                        res?.status === "added" || res?.status === "already_added"
                          ? "success"
                          : "info",
                        res?.message || "Проверьте панель быстрых настроек Android."
                      );
                    } catch (err: any) {
                      showNotice("error", String(err));
                    }
                  }}
                  className="w-full py-2 px-3 rounded-xl bg-cyan-500/15 hover:bg-cyan-500/24 text-[11px] font-bold text-cyan-200 flex items-center justify-center gap-2 transition cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5 text-cyan-300" />
                  <span>Добавить значок туннеля в верхнюю панель</span>
                </button>
              </div>
            )}

            {/* MOBILE BATTERY OPTIMIZATION EXEMPTION */}
            {(settingsCategory === "all" || settingsCategory === "system") && isMobilePlatform && (
              <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="w-8 h-8 rounded-xl bg-emerald-500/12 flex items-center justify-center shrink-0">
                      <ShieldCheck
                        className={`w-4 h-4 shrink-0 ${
                          batteryOptIgnored ? "text-emerald-400" : "text-amber-400"
                        }`}
                      />
                    </div>
                    <div>
                      <h3 className="text-xs font-bold text-white">
                        Фоновая работа (оптимизация батареи)
                      </h3>
                      <p className="text-[10px] text-slate-400">
                        Защита от автоматического отключения VPN системой Android / OneUI в фоне
                      </p>
                    </div>
                  </div>
                  <span
                    className={`px-2 py-0.5 rounded-full text-[9.5px] font-bold shrink-0 ${
                      batteryOptIgnored
                        ? "bg-emerald-500/16 text-emerald-300"
                        : "bg-amber-500/16 text-amber-300"
                    }`}
                  >
                    {batteryOptIgnored ? "Без ограничений" : "Ограничено"}
                  </span>
                </div>
                {!batteryOptIgnored && (
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        const res = await invoke<{ ignored?: boolean; message?: string }>(
                          "request_battery_optimization_exemption"
                        );
                        if (res?.ignored) setBatteryOptIgnored(true);
                        if (res?.message) showNotice("info", res.message);
                      } catch (err: any) {
                        showNotice("error", String(err));
                      }
                    }}
                    className="w-full py-2 px-3 rounded-xl bg-amber-500/16 hover:bg-amber-500/24 text-[11px] font-bold text-amber-200 flex items-center justify-center gap-2 transition cursor-pointer"
                  >
                    <ShieldCheck className="w-3.5 h-3.5 text-amber-300" />
                    <span>Отключить ограничение батареи для NeuroVeil VPN</span>
                  </button>
                )}
              </div>
            )}

            {/* SYSTEM AUTOSTART & TRAY BEHAVIOR SECTION */}
            {(settingsCategory === "all" || settingsCategory === "system") && (
            <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                  <Monitor className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                </div>
                <div>
                  <h3 className="text-xs font-bold text-white">
                    {isMobilePlatform ? "Поведение при запуске" : t.systemSectionTitle}
                  </h3>
                  <p className="text-[10px] text-slate-400">
                    {isMobilePlatform
                      ? "Автоматическое подключение к активному профилю при открытии приложения"
                      : t.systemSectionSubtitle}
                  </p>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-1.5 pt-0.5">
                {/* Autostart Toggle (Windows only) */}
                {!isMobilePlatform && (
                  <div
                    onClick={() => handleUpdateSystemSettings({ autostart: !autostart })}
                    className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                  >
                    <div className="min-w-0 pr-1">
                      <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        {t.autostartTitle}
                      </div>
                      <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                        {t.autostartDesc}
                      </div>
                    </div>
                    <div
                      className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                        autostart
                          ? "theme-toggle-on"
                          : "nv-toggle-track"
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                          autostart ? "translate-x-4" : "translate-x-0"
                        }`}
                      />
                    </div>
                  </div>
                )}

                {/* Start Minimized Toggle (Windows only) */}
                {!isMobilePlatform && (
                  <div
                    onClick={() => handleUpdateSystemSettings({ startMinimized: !startMinimized })}
                    className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                  >
                    <div className="min-w-0 pr-1">
                      <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        {t.startMinimizedTitle}
                      </div>
                      <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                        {t.startMinimizedDesc}
                      </div>
                    </div>
                    <div
                      className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                        startMinimized
                          ? "theme-toggle-on"
                          : "nv-toggle-track"
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                          startMinimized ? "translate-x-4" : "translate-x-0"
                        }`}
                      />
                    </div>
                  </div>
                )}

                {/* Close to Tray Toggle (Windows only) */}
                {!isMobilePlatform && (
                  <div
                    onClick={() => handleUpdateSystemSettings({ closeToTray: !closeToTray })}
                    className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                  >
                    <div className="min-w-0 pr-1">
                      <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        {t.closeToTrayTitle}
                      </div>
                      <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                        {t.closeToTrayDesc}
                      </div>
                    </div>
                    <div
                      className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                        closeToTray
                          ? "theme-toggle-on"
                          : "nv-toggle-track"
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                          closeToTray ? "translate-x-4" : "translate-x-0"
                        }`}
                      />
                    </div>
                  </div>
                )}

                {/* Auto-connect on startup Toggle */}
                <div
                  onClick={() => handleUpdateSystemSettings({ autoConnect: !autoConnect })}
                  className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                >
                  <div className="min-w-0 pr-1">
                    <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                      {t.autoConnectTitle}
                    </div>
                    <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      {t.autoConnectDesc}
                    </div>
                  </div>
                  <div
                    className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                      autoConnect
                        ? "theme-toggle-on"
                        : "nv-toggle-track"
                    }`}
                  >
                    <div
                      className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                        autoConnect ? "translate-x-4" : "translate-x-0"
                      }`}
                    />
                  </div>
                </div>

                {/* Kill External VPN Clients on Connect Toggle (PC ONLY) */}
                {!isMobilePlatform && (
                  <div
                    onClick={() =>
                      handleUpdateSystemSettings({
                        killExternalVpnOnConnect: !killExternalVpnOnConnect,
                      })
                    }
                    className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                  >
                    <div className="min-w-0 pr-1">
                      <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                        {language === "en"
                          ? "Close other VPN clients on connect"
                          : "Закрывать сторонние VPN при подключении"}
                      </div>
                      <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                        {language === "en"
                          ? "Automatically stops conflicting third-party VPN clients and services before starting the tunnel"
                          : "Автоматически завершает конфликтующие сторонние VPN-клиенты и их службы перед запуском туннеля"}
                      </div>
                    </div>
                    <div
                      className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                        killExternalVpnOnConnect ? "theme-toggle-on" : "nv-toggle-track"
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                          killExternalVpnOnConnect ? "translate-x-4" : "translate-x-0"
                        }`}
                      />
                    </div>
                  </div>
                )}
                {/* Auto-check for updates Toggle */}
                <div
                  onClick={() =>
                    handleUpdateSystemSettings({
                      autoCheckUpdates: !autoCheckUpdates,
                      ...(autoCheckUpdates ? { autoInstallUpdates: false } : {}),
                    })
                  }
                  className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5 group"
                >
                  <div className="min-w-0 pr-1">
                    <div className="text-[11.5px] font-bold text-white group-hover:text-cyan-200 transition">
                      {language === "en"
                        ? "Automatic update check"
                        : "Автопроверка обновлений"}
                    </div>
                    <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      {language === "en"
                        ? "Check for new versions at startup and every 3 hours (turn off for manual checks only)"
                        : "Проверять наличие новых версий при запуске и каждые 3 часа (отключите для ручной проверки)"}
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

                {/* Auto-install updates Toggle */}
                <div
                  onClick={() =>
                    handleUpdateSystemSettings({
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
                        ? "Automatically download and install new releases as soon as they are detected"
                        : "Автоматически скачивать и устанавливать новые версии сразу после обнаружения"}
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
            </div>
            )}

            {/* DESKTOP WINDOW SCALING SECTION (PC ONLY) */}
            {(settingsCategory === "all" || settingsCategory === "appearance") && !isMobilePlatform && (
              <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                      <Sliders className={`w-4 h-4 shrink-0 ${currentTheme.styles.accentText}`} />
                    </div>
                    <div className="min-w-0">
                      <h3 className="text-xs font-bold text-white">
                        {language === "en" ? "Window scale" : "Масштаб окна приложения"}
                      </h3>
                      <p className="text-[10px] text-slate-400">
                        {language === "en"
                          ? "Shrink or enlarge the desktop client window (65% – 125%)"
                          : "Уменьшите или увеличьте размер окна клиента на ПК (65% – 125%)"}
                      </p>
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <span className="text-[10.5px] px-2.5 py-0.5 rounded-full bg-cyan-500/16 text-cyan-300 font-mono font-bold">
                      {Math.round(windowScale * 100)}%
                    </span>
                    {Math.round(windowScale * 100) !== 100 && (
                      <button
                        type="button"
                        onClick={() => void handleSetWindowScale(1.0)}
                        className="w-6 h-6 rounded-lg nv-tonal-btn text-slate-300 hover:text-white flex items-center justify-center cursor-pointer"
                        title={language === "en" ? "Reset to 100%" : "Сбросить до 100%"}
                      >
                        <RotateCcw className="w-3 h-3" />
                      </button>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleSetWindowScale(windowScale - 0.05)}
                    disabled={windowScale <= 0.65}
                    className="w-7 h-7 rounded-lg nv-tonal-btn text-slate-200 flex items-center justify-center cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed shrink-0"
                    title={language === "en" ? "Decrease (-5%)" : "Уменьшить (-5%)"}
                  >
                    <Minus className="w-3.5 h-3.5" />
                  </button>
                  <input
                    type="range"
                    min={65}
                    max={125}
                    step={5}
                    value={Math.round(windowScale * 100)}
                    onChange={(e) => {
                      const pct = Number(e.target.value);
                      if (Number.isFinite(pct)) {
                        void handleSetWindowScale(pct / 100);
                      }
                    }}
                    className="flex-1 accent-cyan-400 cursor-pointer h-1.5"
                  />
                  <button
                    type="button"
                    onClick={() => void handleSetWindowScale(windowScale + 0.05)}
                    disabled={windowScale >= 1.25}
                    className="w-7 h-7 rounded-lg nv-tonal-btn text-slate-200 flex items-center justify-center cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed shrink-0"
                    title={language === "en" ? "Increase (+5%)" : "Увеличить (+5%)"}
                  >
                    <Plus className="w-3.5 h-3.5" />
                  </button>
                </div>

                <div className="nv-stats-strip p-1 rounded-xl grid grid-cols-5 gap-1">
                  {[70, 80, 90, 100, 110].map((pct) => {
                    const isActive = Math.round(windowScale * 100) === pct;
                    return (
                      <button
                        key={pct}
                        type="button"
                        onClick={() => void handleSetWindowScale(pct / 100)}
                        className={`py-1 rounded-lg text-[10.5px] font-mono font-semibold cursor-pointer nv-seg-btn ${
                          isActive ? "is-active" : ""
                        }`}
                      >
                        {pct}%
                      </button>
                    );
                  })}
                </div>
              </div>
            )}

            {/* INTERFACE LANGUAGE SECTION */}
            {(settingsCategory === "all" || settingsCategory === "appearance") && (
            <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                  <Languages className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                </div>
                <div>
                  <h3 className="text-xs font-bold text-white">{t.languageSectionTitle}</h3>
                  <p className="text-[10px] text-slate-400">{t.languageSectionSubtitle}</p>
                </div>
              </div>

              <div className="nv-stats-strip p-1.5 rounded-xl grid grid-cols-2 gap-1.5">
                {/* Russian Card */}
                <button
                  type="button"
                  onClick={() => handleUpdateSystemSettings({ language: "ru" })}
                  className={`routing-segment-btn p-2.5 rounded-lg cursor-pointer transition-all flex items-center justify-between ${
                    language === "ru" ? "is-active" : ""
                  }`}
                >
                  <div className="flex items-center gap-2">
                    <div className="w-6 h-6 rounded-md bg-cyan-500/14 flex items-center justify-center font-black font-mono text-[10px] text-cyan-300 shrink-0">
                      RU
                    </div>
                    <div className="text-left">
                      <div className="text-[11.5px] font-bold">{t.langRu}</div>
                      <div className="text-[9.5px] opacity-70">Русский</div>
                    </div>
                  </div>
                  <span
                    className={`w-4 h-4 rounded-full flex items-center justify-center shrink-0 ${
                      language === "ru"
                        ? "bg-cyan-500 text-white"
                        : isLightTheme
                        ? "bg-slate-200"
                        : "bg-white/10"
                    }`}
                  >
                    {language === "ru" && <Check className="w-2.5 h-2.5 stroke-[3]" />}
                  </span>
                </button>

                {/* English Card */}
                <button
                  type="button"
                  onClick={() => handleUpdateSystemSettings({ language: "en" })}
                  className={`routing-segment-btn p-2.5 rounded-lg cursor-pointer transition-all flex items-center justify-between ${
                    language === "en" ? "is-active" : ""
                  }`}
                >
                  <div className="flex items-center gap-2">
                    <div className="w-6 h-6 rounded-md bg-cyan-500/14 flex items-center justify-center font-black font-mono text-[10px] text-cyan-300 shrink-0">
                      EN
                    </div>
                    <div className="text-left">
                      <div className="text-[11.5px] font-bold">{t.langEn}</div>
                      <div className="text-[9.5px] opacity-70">English</div>
                    </div>
                  </div>
                  <span
                    className={`w-4 h-4 rounded-full flex items-center justify-center shrink-0 ${
                      language === "en"
                        ? "bg-cyan-500 text-white"
                        : isLightTheme
                        ? "bg-slate-200"
                        : "bg-white/10"
                    }`}
                  >
                    {language === "en" && <Check className="w-2.5 h-2.5 stroke-[3]" />}
                  </span>
                </button>
              </div>
            </div>
            )}

            {/* THEMES & APPEARANCE SECTION */}
            {(settingsCategory === "all" || settingsCategory === "appearance") && (
            <div className="p-3.5 rounded-2xl nv-vps-card space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-1.5">
                <div className="flex items-center gap-2.5">
                  <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                    <Palette className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                  </div>
                  <div>
                    <h3 className="text-xs font-bold text-white">{t.themesSectionTitle}</h3>
                    <p className="text-[10px] text-slate-400">{t.themesSectionSubtitle}</p>
                  </div>
                </div>
                <span className="text-[10px] px-2.5 py-0.5 rounded-full nv-vps-chip font-medium">
                  {t.activeTheme}:{" "}
                  <b className="text-white">
                    {isMobilePlatform && mobileAutoTheme
                      ? `${language === "en" ? "Auto" : "Авто"} (${currentTheme.name})`
                      : currentTheme.name}
                  </b>
                </span>
              </div>

              {/* Theme Grid Cards */}
              <div className="grid grid-cols-3 gap-2 pt-0.5">
                {THEMES.filter((th) => !isMobilePlatform || !th.isAcrylic).map((theme) => {
                  const isSelected =
                    theme.id === effectiveThemeId && !(isMobilePlatform && mobileAutoTheme);
                  return (
                    <div
                      key={theme.id}
                      onClick={() => handleSelectTheme(theme.id)}
                      style={
                        isSelected
                          ? {
                              borderColor: "var(--color-accent-border)",
                              boxShadow: "0 0 12px -2px var(--color-accent-glow)",
                            }
                          : undefined
                      }
                      className={`p-2 rounded-xl cursor-pointer nv-key-row text-left relative group flex flex-col justify-between ${
                        isSelected ? "is-selected" : ""
                      }`}
                    >
                      <div>
                        {/* Swatch Previews */}
                        <div className="flex items-center justify-between gap-1 mb-1.5">
                          <div className="flex items-center gap-1">
                            <div
                              className={`w-2.5 h-2.5 rounded-full ${
                                theme.isLight ? "ring-1 ring-slate-400/50" : "ring-1 ring-white/15"
                              }`}
                              style={{ backgroundColor: theme.preview.bg }}
                              title="Background"
                            />
                            <div
                              className={`w-2.5 h-2.5 rounded-full ${
                                theme.isLight ? "ring-1 ring-slate-400/50" : "ring-1 ring-white/15"
                              }`}
                              style={{ backgroundColor: theme.preview.card }}
                              title="Cards"
                            />
                            <div
                              className="w-2.5 h-2.5 rounded-full ring-1 ring-white/15"
                              style={{ backgroundColor: theme.preview.accent }}
                              title="Color Note Accent"
                            />
                            <div
                              className="w-2.5 h-2.5 rounded-full ring-1 ring-white/15"
                              style={{ backgroundColor: theme.preview.secondary }}
                              title="Secondary Accent"
                            />
                          </div>
                          {isSelected ? (
                            <span className="w-4 h-4 rounded-full bg-cyan-500/20 flex items-center justify-center shrink-0">
                              <Check className="w-2.5 h-2.5 text-cyan-400" />
                            </span>
                          ) : (
                            <span className="text-[8px] px-1.5 py-0.2 rounded-md nv-vps-chip font-medium shrink-0">
                              {theme.isLight ? "Light" : "Dark"}
                            </span>
                          )}
                        </div>

                        <div className="text-[10.5px] font-bold text-white group-hover:text-cyan-200 transition truncate mb-0.5">
                          {theme.name}
                        </div>

                        <p
                          className="text-[9px] text-slate-400 leading-tight line-clamp-1 mb-2"
                          title={theme.description}
                        >
                          {theme.description}
                        </p>
                      </div>

                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          handleSelectTheme(theme.id);
                        }}
                        className={`w-full py-1 px-1.5 rounded-lg text-[9.5px] font-semibold flex items-center justify-center gap-1 cursor-pointer nv-preset-chip ${
                          isSelected ? "is-active" : ""
                        }`}
                      >
                        {isSelected ? (
                          <>
                            <Check className="w-2.5 h-2.5 text-cyan-400" />
                            <span>{t.themeSelected}</span>
                          </>
                        ) : (
                          <span>{t.applyTheme}</span>
                        )}
                      </button>
                    </div>
                  );
                })}
                {isMobilePlatform && (
                  <div
                    onClick={() => handleSelectTheme("auto")}
                    style={
                      mobileAutoTheme
                        ? {
                            borderColor: "var(--color-accent-border)",
                            boxShadow: "0 0 12px -2px var(--color-accent-glow)",
                          }
                        : undefined
                    }
                    className={`p-2 rounded-xl cursor-pointer nv-key-row text-left relative group flex flex-col justify-between ${
                      mobileAutoTheme ? "is-selected" : ""
                    }`}
                  >
                    <div>
                      <div className="flex items-center justify-between gap-1 mb-1.5">
                        <div className="flex items-center gap-1">
                          <div className="w-2.5 h-2.5 rounded-full bg-black ring-1 ring-white/25" />
                          <div className="w-2.5 h-2.5 rounded-full bg-slate-100 ring-1 ring-slate-400/50" />
                        </div>
                        {mobileAutoTheme ? (
                          <span className="w-4 h-4 rounded-full bg-cyan-500/20 flex items-center justify-center shrink-0">
                            <Check className="w-2.5 h-2.5 text-cyan-400" />
                          </span>
                        ) : (
                          <span className="text-[8px] px-1.5 py-0.2 rounded-md nv-vps-chip font-medium shrink-0">
                            Auto
                          </span>
                        )}
                      </div>
                      <div className="text-[10.5px] font-bold text-white group-hover:text-cyan-200 transition truncate mb-0.5">
                        {language === "en" ? "System Auto" : "Системная"}
                      </div>
                      <p className="text-[9px] text-slate-400 leading-tight line-clamp-1 mb-2">
                        {language === "en"
                          ? "Follows device theme"
                          : "Как в настройках Android"}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleSelectTheme("auto");
                      }}
                      className={`w-full py-1 px-1.5 rounded-lg text-[9.5px] font-semibold flex items-center justify-center gap-1 cursor-pointer nv-preset-chip ${
                        mobileAutoTheme ? "is-active" : ""
                      }`}
                    >
                      {mobileAutoTheme ? (
                        <>
                          <Check className="w-2.5 h-2.5 text-cyan-400" />
                          <span>{t.themeSelected}</span>
                        </>
                      ) : (
                        <span>{t.applyTheme}</span>
                      )}
                    </button>
                  </div>
                )}
              </div>
            </div>
            )}

            {/* SYSTEM & CORE SECTION */}
            {(settingsCategory === "all" || settingsCategory === "core") && (
            <div className="p-4 rounded-2xl nv-vps-card space-y-3">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                  <Cpu className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                </div>
                <div>
                  <h3 className="text-xs font-bold text-white">{t.coreSectionTitle}</h3>
                  <p className="text-[10px] text-slate-400">
                    {isMobilePlatform
                      ? "Встроенное ядро libbox (sing-box) и журнал событий VPN-сервиса"
                      : t.coreSectionSubtitle}
                  </p>
                </div>
              </div>

              <div className="nv-stats-strip rounded-xl p-3 space-y-2.5 divide-y divide-white/6">
                <div className="space-y-1">
                  <span className="text-[10px] text-slate-400">{t.coreVersionLabel}</span>
                  <div className="text-xs font-mono font-semibold text-white flex items-center gap-2">
                    <span className="w-2 h-2 rounded-full bg-emerald-400 shadow-[0_0_6px_#34d399] shrink-0" />
                    <span className="truncate">{status.singbox_version || "sing-box (готов)"}</span>
                  </div>
                </div>

                <div className="pt-2.5 space-y-1">
                  <span className="text-[10px] text-slate-400">{t.coreDriverLabel}</span>
                  <div className="text-xs font-mono font-semibold text-white flex items-center gap-2">
                    <span className="w-2 h-2 rounded-full bg-emerald-400 shadow-[0_0_6px_#34d399] shrink-0" />
                    <span className="truncate">
                      {isMobilePlatform
                        ? "Android VpnService (libbox Layer-3 TUN)"
                        : "wintun.dll (High-performance Layer-3 TUN)"}
                    </span>
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {!isMobilePlatform && (
                  <button
                    type="button"
                    onClick={handleDownloadCore}
                    disabled={downloadingCore}
                    className="h-8 px-3 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${downloadingCore ? "animate-spin" : ""}`} />
                    {downloadingCore ? "Проверка..." : t.reinstallCoreBtn}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void openPopupWindow("logs")}
                  className="h-8 px-3 rounded-xl nv-tonal-btn text-xs font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer"
                >
                  <Terminal className="w-3.5 h-3.5" />
                  Журнал ядра
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await invoke("clear_core_logs");
                      showNotice("info", "Журнал логов ядра очищен");
                    } catch (err: any) {
                      showNotice("error", String(err));
                    }
                  }}
                  className="h-8 px-3 rounded-xl nv-tonal-btn text-xs font-medium text-slate-400 hover:text-slate-200 cursor-pointer"
                >
                  {t.clearLogsBtn}
                </button>
              </div>
            </div>
            )}

            {/* BACKUPS & FACTORY RESET SECTION */}
            {(settingsCategory === "all" || settingsCategory === "core") && (
            <div className="p-4 rounded-2xl nv-vps-card space-y-3">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                  <Save className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                </div>
                <div>
                  <h3 className="text-xs font-bold text-white">
                    Резервные копии и сброс настроек
                  </h3>
                  <p className="text-[10px] text-slate-400">
                    Экспорт и восстановление профилей ({profiles.length}), правил и параметров или полный сброс
                  </p>
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={handleExportBackup}
                  disabled={backupBusy !== "idle" || resetBusy}
                  className="h-9 px-3 rounded-xl bg-cyan-500/16 hover:bg-cyan-500/24 disabled:opacity-50 border border-cyan-500/45 text-xs font-semibold text-cyan-300 flex items-center justify-center gap-1.5 transition cursor-pointer"
                >
                  <Download className="w-3.5 h-3.5" />
                  {backupBusy === "export" ? "Сохранение..." : "Создать бэкап"}
                </button>

                <button
                  type="button"
                  onClick={handleImportBackup}
                  disabled={backupBusy !== "idle" || resetBusy}
                  className="h-9 px-3 rounded-xl nv-tonal-btn disabled:opacity-50 text-xs font-semibold text-slate-200 flex items-center justify-center gap-1.5 cursor-pointer"
                >
                  <Upload className="w-3.5 h-3.5" />
                  {backupBusy === "import" ? "Восстановление..." : "Восстановить из файла"}
                </button>
              </div>

              <div className="pt-3 border-t border-white/6 space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-rose-300 flex items-center gap-1.5">
                      <AlertTriangle className="w-3.5 h-3.5 shrink-0" />
                      <span>Сброс до заводских настроек</span>
                    </div>
                    <p className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      Удалит все туннели, правила, параметры и сбросит тему оформления (ядро sing-box сохранится).
                    </p>
                  </div>
                  {!confirmFactoryReset && (
                    <button
                      type="button"
                      onClick={() => setConfirmFactoryReset(true)}
                      disabled={resetBusy || backupBusy !== "idle"}
                      className="h-8 px-3 rounded-xl bg-rose-500/14 hover:bg-rose-500/24 border border-rose-500/45 text-xs font-semibold text-rose-300 flex items-center gap-1.5 transition cursor-pointer shrink-0"
                    >
                      <RotateCcw className="w-3.5 h-3.5" />
                      Сбросить
                    </button>
                  )}
                </div>

                {confirmFactoryReset && (
                  <div className="p-2.5 rounded-xl bg-rose-500/12 flex flex-wrap items-center justify-between gap-2">
                    <span className="text-[11px] font-medium text-rose-200">
                      Точно удалить все данные и сбросить настройки?
                    </span>
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        onClick={handleFactoryReset}
                        disabled={resetBusy}
                        className="h-7 px-2.5 rounded-lg bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-[11px] font-bold text-white transition cursor-pointer keep-white"
                      >
                        {resetBusy ? "Сброс..." : "Подтвердить сброс"}
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmFactoryReset(false)}
                        disabled={resetBusy}
                        className="h-7 px-2.5 rounded-lg nv-tonal-btn text-[11px] font-medium text-slate-300 cursor-pointer"
                      >
                        Отмена
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>
            )}

            {/* Bottom Footer Bar */}
            <div className="py-2.5 px-3 rounded-xl nv-stats-strip text-[10.5px] text-slate-400 text-center">
              <span className="font-semibold text-slate-300">NeuroVeil VPN v{APP_VERSION} (Build {APP_BUILD})</span>
            </div>

          </div>
  );
});
