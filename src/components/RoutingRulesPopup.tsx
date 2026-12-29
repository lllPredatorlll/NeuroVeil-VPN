import React from "react";
import { RoutingConfig } from "../types";
import { parseRoutingListText } from "../utils/formatters";
import { Bookmark, Cpu, FileCode, FolderOpen, Globe, Layers, Save, Shield, Sparkles, Trash2, Zap } from "lucide-react";

export interface RoutingRulesPopupProps {
  addProcessItem: (target: "proxy" | "direct", value: string, deferVpnReload?: boolean) => void;
  closePopupWindow: (skipDraftRestore?: boolean) => Promise<void>;
  directDomainsText: string;
  directIpsText: string;
  directProcessesList: string[];
  handleAddInstalledRuApps: () => Promise<void>;
  handleOpenProcessModal: (target: "proxy" | "direct") => Promise<void>;
  handlePickExeFile: (target: "proxy" | "direct") => Promise<void>;
  handlePickFolder: (target: "proxy" | "direct") => Promise<void>;
  handleSavePresetFromRulesModal: (targetList: "proxy" | "direct", editPresetId: string | null) => Promise<void>;
  isMobilePlatform: boolean;
  manualDirectProcInput: string;
  manualProxyProcInput: string;
  popupEditPresetId: string | null;
  popupRulesTarget: "proxy" | "direct";
  presetDraftName: string;
  presetNameError: boolean;
  presetNameInputRef: React.MutableRefObject<HTMLInputElement | null>;
  proxyDomainsText: string;
  proxyIpsText: string;
  proxyProcessesList: string[];
  removeProcessItem: (target: "proxy" | "direct", value: string, deferVpnReload?: boolean) => void;
  routing: RoutingConfig;
  savingPresetDraft: boolean;
  setDirectDomainsText: (value: React.SetStateAction<string>) => void;
  setDirectIpsText: (value: React.SetStateAction<string>) => void;
  setDirectProcessesList: (value: React.SetStateAction<string[]>) => void;
  setManualDirectProcInput: (value: React.SetStateAction<string>) => void;
  setManualProxyProcInput: (value: React.SetStateAction<string>) => void;
  setPresetDraftName: (value: React.SetStateAction<string>) => void;
  setPresetNameError: (value: React.SetStateAction<boolean>) => void;
  setProxyDomainsText: (value: React.SetStateAction<string>) => void;
  setProxyIpsText: (value: React.SetStateAction<string>) => void;
  setProxyProcessesList: (value: React.SetStateAction<string[]>) => void;
}

export const RoutingRulesPopup: React.FC<RoutingRulesPopupProps> = React.memo(({
  addProcessItem,
  closePopupWindow,
  directDomainsText,
  directIpsText,
  directProcessesList,
  handleAddInstalledRuApps,
  handleOpenProcessModal,
  handlePickExeFile,
  handlePickFolder,
  handleSavePresetFromRulesModal,
  isMobilePlatform,
  manualDirectProcInput,
  manualProxyProcInput,
  popupEditPresetId,
  popupRulesTarget,
  presetDraftName,
  presetNameError,
  presetNameInputRef,
  proxyDomainsText,
  proxyIpsText,
  proxyProcessesList,
  removeProcessItem,
  routing,
  savingPresetDraft,
  setDirectDomainsText,
  setDirectIpsText,
  setDirectProcessesList,
  setManualDirectProcInput,
  setManualProxyProcInput,
  setPresetDraftName,
  setPresetNameError,
  setProxyDomainsText,
  setProxyIpsText,
  setProxyProcessesList,
}) => {
          const isOnlySelectedModeModal = popupRulesTarget === "proxy";
          const proxyDomCount = parseRoutingListText(proxyDomainsText).length;
          const proxyIpCount = parseRoutingListText(proxyIpsText).length;
          const directDomCount = parseRoutingListText(directDomainsText).length;
          const directIpCount = parseRoutingListText(directIpsText).length;
          const proxyTotal = proxyProcessesList.length + proxyDomCount + proxyIpCount;
          const directTotal = directProcessesList.length + directDomCount + directIpCount;

          const appendRuDirectDomains = () => {
            const current = parseRoutingListText(directDomainsText);
            const set = new Set(current.map((s) => s.toLowerCase()));
            const toAdd = [".ru", ".su", ".xn--p1ai"].filter((d) => !set.has(d));
            if (toAdd.length === 0) return;
            setDirectDomainsText([...current, ...toAdd].join("\n"));
          };

          const renderProxyColumn = (isPrimary: boolean) => (
            <div className="space-y-2.5">
              <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-cyan-500/12 border border-cyan-500/30">
                <div className="flex items-center gap-2 min-w-0">
                  <Shield className="w-4 h-4 text-cyan-300 shrink-0" />
                  <div className="min-w-0">
                    <div className="text-xs font-extrabold text-cyan-200 uppercase tracking-wide">
                      {isPrimary ? "Через VPN (основной список)" : "Принудительно через VPN (исключения)"}
                    </div>
                    <div className="text-[10px] text-cyan-300/75 truncate">
                      {isPrimary
                        ? "Эти приложения, домены и IP идут в VPN-туннель"
                        : "Идут через VPN даже поверх исключений из левого столбца"}
                    </div>
                  </div>
                </div>
                <span className="text-[10.5px] font-mono font-bold px-2 py-0.5 rounded-full bg-cyan-500/20 text-cyan-200 shrink-0">
                  {proxyTotal}
                </span>
              </div>

              <div className="p-3 rounded-xl bg-[#080d19] border border-cyan-500/25 space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-bold uppercase tracking-wider text-cyan-400 flex items-center gap-1.5">
                    <Cpu className="w-3.5 h-3.5" />
                    {isMobilePlatform
                      ? `Приложения Android ЧЕРЕЗ VPN (${proxyProcessesList.length})`
                      : `Приложения, процессы и папки (${proxyProcessesList.length})`}
                  </span>
                </div>

                <div className="flex flex-wrap gap-1.5">
                  {!isMobilePlatform && (
                    <>
                      <button
                        type="button"
                        onClick={() => handlePickExeFile("proxy")}
                        className="px-2.5 py-1 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-[11px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer"
                      >
                        <FileCode className="w-3 h-3" /> + Файл (.exe)
                      </button>
                      <button
                        type="button"
                        onClick={() => handlePickFolder("proxy")}
                        className="px-2.5 py-1 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-[11px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer"
                      >
                        <FolderOpen className="w-3 h-3" /> + Папка
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    onClick={() => handleOpenProcessModal("proxy")}
                    className="px-2.5 py-1 rounded-lg bg-indigo-500/15 hover:bg-indigo-500/25 border border-indigo-500/30 text-[11px] font-semibold text-indigo-300 flex items-center gap-1 transition cursor-pointer"
                  >
                    <Cpu className="w-3 h-3" /> {isMobilePlatform ? "+ Выбрать приложение" : "+ Из запущенных"}
                  </button>
                </div>

                <div className="flex gap-1.5">
                  <input
                    type="text"
                    placeholder={
                      isMobilePlatform
                        ? "ID пакета Android (например org.telegram.messenger)..."
                        : "Имя процесса (chrome.exe, Discord.exe) или папка..."
                    }
                    value={manualProxyProcInput}
                    onChange={(e) => setManualProxyProcInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        addProcessItem("proxy", manualProxyProcInput);
                        setManualProxyProcInput("");
                      }
                    }}
                    className="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      addProcessItem("proxy", manualProxyProcInput);
                      setManualProxyProcInput("");
                    }}
                    className="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 cursor-pointer shrink-0"
                  >
                    Добавить
                  </button>
                </div>

                <div className="h-36 overflow-y-auto rounded-lg bg-[#050811] border border-slate-800/80 p-1.5 space-y-1 custom-scrollbar">
                  {proxyProcessesList.length === 0 ? (
                    <div className="h-full flex items-center justify-center text-[11px] text-slate-500 text-center px-3">
                      {isMobilePlatform
                        ? "Список пуст. Выберите приложение Android из установленных или введите ID пакета."
                        : "Список пуст. Добавьте .exe файл, папку или выберите из запущенных процессов."}
                    </div>
                  ) : (
                    proxyProcessesList.map((item, idx) => {
                      const isPath = item.includes("\\") || item.includes("/");
                      const isExe = item.toLowerCase().endsWith(".exe");
                      return (
                        <div
                          key={idx}
                          className="flex items-center justify-between px-2 py-1 rounded bg-[#0e1628] border border-slate-800 text-xs"
                        >
                          <div className="flex items-center gap-1.5 min-w-0 flex-1 pr-2">
                            {isPath && !isExe ? (
                              <FolderOpen className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                            ) : isPath ? (
                              <FileCode className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                            ) : (
                              <Cpu className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
                            )}
                            <div className="truncate font-mono text-[11px] text-slate-200" title={item}>
                              {item}
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={() => removeProcessItem("proxy", item)}
                            className="text-slate-500 hover:text-rose-400 p-0.5 shrink-0 cursor-pointer"
                            title="Удалить"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>

              <div className="p-3 rounded-xl bg-[#080d19] border border-cyan-500/25 space-y-1.5">
                <label className="text-[11px] font-bold uppercase tracking-wider text-cyan-400 flex items-center justify-between gap-1.5">
                  <span className="flex items-center gap-1.5">
                    <Globe className="w-3.5 h-3.5 shrink-0" />
                    <span>Домены ЧЕРЕЗ VPN</span>
                  </span>
                  <span className="text-[10px] font-mono text-cyan-300/80">
                    {proxyDomCount}
                  </span>
                </label>
                <textarea
                  rows={3}
                  value={proxyDomainsText}
                  placeholder="youtube.com, discord.com, openai.com&#10;или по одному на строку"
                  onChange={(e) => {
                    setProxyDomainsText(e.target.value);
                  }}
                  className="w-full p-2.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs font-mono text-slate-200 focus:border-cyan-500 focus:outline-none"
                />
              </div>

              <div className="p-3 rounded-xl bg-[#080d19] border border-cyan-500/25 space-y-1.5">
                <label className="text-[11px] font-bold uppercase tracking-wider text-cyan-400 flex items-center justify-between gap-1.5">
                  <span className="flex items-center gap-1.5">
                    <Layers className="w-3.5 h-3.5 shrink-0" />
                    <span>IP-адреса и CIDR ЧЕРЕЗ VPN</span>
                  </span>
                  <span className="text-[10px] font-mono text-cyan-300/80">
                    {proxyIpCount}
                  </span>
                </label>
                <textarea
                  rows={3}
                  value={proxyIpsText}
                  placeholder="1.1.1.1, 8.8.8.8, 149.154.160.0/20"
                  onChange={(e) => {
                    setProxyIpsText(e.target.value);
                  }}
                  className="w-full p-2.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs font-mono text-slate-200 focus:border-cyan-500 focus:outline-none"
                />
              </div>
            </div>
          );

          const renderDirectColumn = (isPrimary: boolean) => (
            <div className="space-y-2.5">
              <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-emerald-500/12 border border-emerald-500/30">
                <div className="flex items-center gap-2 min-w-0">
                  <Zap className="w-4 h-4 text-emerald-300 shrink-0" />
                  <div className="min-w-0">
                    <div className="text-xs font-extrabold text-emerald-200 uppercase tracking-wide">
                      {isPrimary ? "Мимо VPN (исключения)" : "Исключения мимо VPN (напрямую)"}
                    </div>
                    <div className="text-[10px] text-emerald-300/75 truncate">
                      {isPrimary
                        ? "Эти приложения, домены и IP идут напрямую в обход VPN"
                        : "Идут напрямую даже внутри приложений из левого столбца (напр. .ru в Chrome)"}
                    </div>
                  </div>
                </div>
                <span className="text-[10.5px] font-mono font-bold px-2 py-0.5 rounded-full bg-emerald-500/20 text-emerald-200 shrink-0">
                  {directTotal}
                </span>
              </div>

              <div className="p-3 rounded-xl bg-[#061111] border border-emerald-500/25 space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-bold uppercase tracking-wider text-emerald-400 flex items-center gap-1.5">
                    <Cpu className="w-3.5 h-3.5" />
                    {isMobilePlatform
                      ? `Приложения Android МИМО VPN (${directProcessesList.length})`
                      : `Приложения, процессы и папки МИМО VPN (${directProcessesList.length})`}
                  </span>
                </div>

                <div className="flex flex-wrap gap-1.5">
                  {!isMobilePlatform && (
                    <>
                      <button
                        type="button"
                        onClick={() => handlePickExeFile("direct")}
                        className="px-2.5 py-1 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/30 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer"
                      >
                        <FileCode className="w-3 h-3" /> + Файл (.exe)
                      </button>
                      <button
                        type="button"
                        onClick={() => handlePickFolder("direct")}
                        className="px-2.5 py-1 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/30 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer"
                      >
                        <FolderOpen className="w-3 h-3" /> + Папка
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    onClick={() => handleOpenProcessModal("direct")}
                    className="px-2.5 py-1 rounded-lg bg-indigo-500/15 hover:bg-indigo-500/25 border border-indigo-500/30 text-[11px] font-semibold text-indigo-300 flex items-center gap-1 transition cursor-pointer"
                  >
                    <Cpu className="w-3 h-3" /> {isMobilePlatform ? "+ Выбрать приложение" : "+ Из запущенных"}
                  </button>
                  {isMobilePlatform && (
                    <button
                      type="button"
                      onClick={() => void handleAddInstalledRuApps()}
                      className="px-2.5 py-1 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/35 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer"
                    >
                      <Sparkles className="w-3 h-3" /> + Все РУ-приложения
                    </button>
                  )}
                </div>

                {isMobilePlatform && (
                  <p className="text-[10px] leading-snug text-emerald-300/80 bg-emerald-500/5 border border-emerald-500/20 rounded-lg px-2.5 py-1.5">
                    На Android приложения вроде Ozon, Wildberries и банков проверяют наличие VPN-транспорта в системе — добавьте само приложение в этот список (не только домены .ru) и перезапустите его из списка недавних.
                  </p>
                )}

                <div className="flex gap-1.5">
                  <input
                    type="text"
                    placeholder={
                      isMobilePlatform
                        ? "ID пакета Android (например com.whatsapp)..."
                        : "Имя процесса (cs2.exe, Tanki.exe) или папка..."
                    }
                    value={manualDirectProcInput}
                    onChange={(e) => setManualDirectProcInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        addProcessItem("direct", manualDirectProcInput);
                        setManualDirectProcInput("");
                      }
                    }}
                    className="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-emerald-500 focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      addProcessItem("direct", manualDirectProcInput);
                      setManualDirectProcInput("");
                    }}
                    className="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 cursor-pointer shrink-0"
                  >
                    Добавить
                  </button>
                </div>

                <div className="h-36 overflow-y-auto rounded-lg bg-[#040b0b] border border-slate-800/80 p-1.5 space-y-1 custom-scrollbar">
                  {directProcessesList.length === 0 ? (
                    <div className="h-full flex items-center justify-center text-[11px] text-slate-500 text-center px-3">
                      {isMobilePlatform
                        ? "Список пуст. Выберите приложение Android из установленных или введите ID пакета."
                        : "Список пуст. Добавьте .exe файл, папку или выберите из запущенных процессов."}
                    </div>
                  ) : (
                    directProcessesList.map((item, idx) => {
                      const isPath = item.includes("\\") || item.includes("/");
                      const isExe = item.toLowerCase().endsWith(".exe");
                      return (
                        <div
                          key={idx}
                          className="flex items-center justify-between px-2 py-1 rounded bg-[#091818] border border-slate-800 text-xs"
                        >
                          <div className="flex items-center gap-1.5 min-w-0 flex-1 pr-2">
                            {isPath && !isExe ? (
                              <FolderOpen className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                            ) : isPath ? (
                              <FileCode className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                            ) : (
                              <Cpu className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
                            )}
                            <div className="truncate font-mono text-[11px] text-slate-200" title={item}>
                              {item}
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={() => removeProcessItem("direct", item)}
                            className="text-slate-500 hover:text-rose-400 p-0.5 shrink-0 cursor-pointer"
                            title="Удалить"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      );
                    })
                  )}
                </div>
              </div>

              <div className="p-3 rounded-xl bg-[#061111] border border-emerald-500/25 space-y-1.5">
                <div className="flex items-center justify-between gap-1.5 flex-wrap">
                  <label className="text-[11px] font-bold uppercase tracking-wider text-emerald-400 flex items-center gap-1.5">
                    <Globe className="w-3.5 h-3.5 shrink-0" />
                    <span>Домены МИМО VPN</span>
                  </label>
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={appendRuDirectDomains}
                      className="px-2 py-0.5 rounded-md bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/35 text-[10px] font-mono font-semibold text-emerald-200 cursor-pointer transition"
                      title="Добавить .ru, .su, .рф в список доменов мимо VPN"
                    >
                      + .ru / .su / .рф
                    </button>
                    <span className="text-[10px] font-mono text-emerald-300/80">
                      {directDomCount}
                    </span>
                  </div>
                </div>
                <textarea
                  rows={3}
                  value={directDomainsText}
                  placeholder=".ru, adminvps.ru, vk.com, yandex.ru&#10;или по одному на строку"
                  onChange={(e) => {
                    setDirectDomainsText(e.target.value);
                  }}
                  className="w-full p-2.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs font-mono text-slate-200 focus:border-emerald-500 focus:outline-none"
                />
              </div>

              <div className="p-3 rounded-xl bg-[#061111] border border-emerald-500/25 space-y-1.5">
                <label className="text-[11px] font-bold uppercase tracking-wider text-emerald-400 flex items-center justify-between gap-1.5">
                  <span className="flex items-center gap-1.5">
                    <Layers className="w-3.5 h-3.5 shrink-0" />
                    <span>IP-адреса и CIDR МИМО VPN</span>
                  </span>
                  <span className="text-[10px] font-mono text-emerald-300/80">
                    {directIpCount}
                  </span>
                </label>
                <textarea
                  rows={3}
                  value={directIpsText}
                  placeholder="192.168.0.0/16, 10.0.0.0/8"
                  onChange={(e) => {
                    setDirectIpsText(e.target.value);
                  }}
                  className="w-full p-2.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs font-mono text-slate-200 focus:border-emerald-500 focus:outline-none"
                />
              </div>
            </div>
          );

          return (
            <div className="flex-1 flex flex-col overflow-hidden">
              <div className="flex items-center justify-between px-4 py-2.5 border-b border-slate-800 bg-[#0b101d] shrink-0">
                <div className="flex items-center gap-2.5 min-w-0">
                  <div
                    className={`w-8 h-8 rounded-lg flex items-center justify-center shrink-0 ${
                      isOnlySelectedModeModal
                        ? "bg-cyan-500/20 border border-cyan-500/40 text-cyan-300"
                        : "bg-emerald-500/20 border border-emerald-500/40 text-emerald-300"
                    }`}
                  >
                    {isOnlySelectedModeModal ? (
                      <Shield className="w-4 h-4" />
                    ) : (
                      <Zap className="w-4 h-4" />
                    )}
                  </div>
                  <div className="min-w-0">
                    <h3 className="text-xs font-bold text-white truncate">
                      {popupEditPresetId ? "Редактирование предустановки" : "Новая предустановка"} •{" "}
                      {isOnlySelectedModeModal
                        ? "Только выбранное через VPN (с исключениями)"
                        : "Весь трафик через VPN (исключения и переопределения)"}
                    </h3>
                    <p className="text-[10px] text-slate-400 truncate">
                      {isOnlySelectedModeModal
                        ? "Слева — что пускать через VPN, справа — домены/IP/процессы-исключения, идущие напрямую. Остальное на ПК идёт напрямую."
                        : "Слева — что пускать мимо VPN, справа — домены/IP/процессы, идущие через VPN поверх исключений."}
                    </p>
                  </div>
                </div>
              </div>

              <div className="flex-1 overflow-y-auto p-3.5 space-y-3 custom-scrollbar select-text">
                {/* Строка ввода имени предустановки */}
                <div
                  className={`p-3 rounded-xl border space-y-1.5 transition ${
                    presetNameError
                      ? "bg-rose-950/25 border-rose-500/70"
                      : isOnlySelectedModeModal
                      ? "bg-[#080d19] border-cyan-500/30"
                      : "bg-[#061111] border-emerald-500/30"
                  }`}
                >
                  <label className="text-[11px] font-bold uppercase tracking-wider text-slate-200 flex items-center justify-between gap-2">
                    <span className="flex items-center gap-1.5">
                      <Bookmark
                        className={`w-3.5 h-3.5 shrink-0 ${
                          presetNameError
                            ? "text-rose-400"
                            : isOnlySelectedModeModal
                            ? "text-cyan-400"
                            : "text-emerald-400"
                        }`}
                      />
                      <span>Название предустановки *</span>
                    </span>
                    {presetNameError && (
                      <span className="text-[10px] normal-case tracking-normal font-semibold text-rose-400">
                        Обязательное поле
                      </span>
                    )}
                  </label>
                  <input
                    ref={presetNameInputRef}
                    type="text"
                    autoFocus
                    value={presetDraftName}
                    onChange={(e) => {
                      setPresetDraftName(e.target.value);
                      if (presetNameError && e.target.value.trim()) {
                        setPresetNameError(false);
                      }
                    }}
                    placeholder="Например: Chrome + обход .ru, Игры и Discord, Мой ПК..."
                    className={`w-full px-3 py-2 rounded-lg bg-[#0b101d] border text-xs font-semibold text-white placeholder:text-slate-500 focus:outline-none transition ${
                      presetNameError
                        ? "border-rose-500 focus:border-rose-400"
                        : "border-slate-700/80 focus:border-cyan-500"
                    }`}
                  />
                </div>

                {/* Двойное расширенное окно для ОБОИХ режимов */}
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
                  {isOnlySelectedModeModal ? (
                    <>
                      {renderProxyColumn(true)}
                      {renderDirectColumn(false)}
                    </>
                  ) : (
                    <>
                      {renderDirectColumn(true)}
                      {renderProxyColumn(false)}
                    </>
                  )}
                </div>

                <div
                  className={`px-3 py-2 rounded-xl border text-[11px] flex items-start gap-2 leading-snug ${
                    isOnlySelectedModeModal
                      ? "bg-cyan-500/8 border-cyan-500/25 text-cyan-100/90"
                      : "bg-emerald-500/8 border-emerald-500/25 text-emerald-100/90"
                  }`}
                >
                  <Sparkles
                    className={`w-3.5 h-3.5 shrink-0 mt-0.5 ${
                      isOnlySelectedModeModal ? "text-cyan-400" : "text-emerald-400"
                    }`}
                  />
                  <span>
                    {isOnlySelectedModeModal ? (
                      <>
                        <b>Приоритет:</b> если слева добавлен <code className="font-mono text-cyan-300">chrome.exe</code>, а справа <code className="font-mono text-emerald-300">.ru</code> — Chrome работает через VPN, но все <code className="font-mono text-emerald-300">.ru</code> сайты внутри него идут напрямую мимо VPS. Все невыбранные программы ПК работают напрямую.
                      </>
                    ) : (
                      <>
                        <b>Приоритет:</b> весь трафик ПК идёт через VPN, кроме списка слева. Если справа указан конкретный домен или IP (например <code className="font-mono text-cyan-300">youtube.com</code>), он пойдёт через VPN даже поверх исключений из левого столбца.
                      </>
                    )}
                  </span>
                </div>
              </div>

              <div className="flex items-center justify-between gap-2 px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] shrink-0">
                <button
                  type="button"
                  onClick={async () => {
                    if (isMobilePlatform) {
                      setProxyProcessesList(routing.proxy_processes || []);
                      setDirectProcessesList(routing.direct_processes || []);
                      setProxyDomainsText((routing.proxy_domains || []).join("\n"));
                      setDirectDomainsText((routing.direct_domains || []).join("\n"));
                      setProxyIpsText((routing.proxy_ips || []).join("\n"));
                      setDirectIpsText((routing.direct_ips || []).join("\n"));
                    }
                    await closePopupWindow();
                  }}
                  className="px-3.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-300 cursor-pointer transition"
                >
                  Отмена
                </button>
                <button
                  type="button"
                  disabled={savingPresetDraft}
                  onClick={() =>
                    void handleSavePresetFromRulesModal(popupRulesTarget, popupEditPresetId)
                  }
                  className="px-4 py-1.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-xs font-bold text-white shadow-md shadow-cyan-600/25 flex items-center gap-1.5 cursor-pointer transition keep-white"
                >
                  <Save className="w-3.5 h-3.5 shrink-0" />
                  <span>{savingPresetDraft ? "Сохранение..." : "Сохранить"}</span>
                </button>
              </div>
            </div>
          );
});
