import React from "react";
import { GeneratedSshKeyPair, ReplaceVpsIpResult, VpnProfile, VpnStatus, VpsContainerInfo, VpsCredentials, VpsMultiProtocolGroup, VpsSshKeyInfo, VpsSshLoginEntry, VpsTrafficFilterCheckResult, VpsTrafficFilterConfig, VpsTrafficFilterStatus } from "../types";
import { downloadTextFile, formatBytes, formatHostPort, isEnigmaKeybookProtocol, isHydraProtocol, parseRoutingListText } from "../utils/formatters";
import { LIGHT_PROTOCOL_COLORS, VPS_DEVICE_PROTOCOLS, VpsDeviceProtocolId, getProtocolBadgeStyle, getProtocolMeta, isProtocolAvailableInContainer } from "../utils/protocols";
import { Activity, Archive, Box, Check, CheckCircle2, ChevronDown, ChevronLeft, ChevronUp, Copy, Download, Edit3, ExternalLink, Eye, EyeOff, FileCode, FileDown, Globe, Key, Layers, Lock, LogOut, Monitor, Play, Plus, Power, QrCode, RefreshCw, RotateCcw, Server, ShieldAlert, ShieldCheck, Sliders, Square, Terminal, Trash2, Upload, UserPlus, Zap } from "lucide-react";

export interface VpsAdminPopupProps {
  adminLoginLoading: boolean;
  buildVpsConfigEntries: (list: VpnProfile[]) => ({ kind: "multi"; keyId: string; groupId: string; groupName: string; containerId?: string | null; profiles: VpnProfile[]; } | { kind: "single"; profile: VpnProfile; })[];
  confirmDeleteContainerId: string | null;
  containerBusyId: string | null;
  copiedId: string | null;
  copiedMultiId: string | null;
  creatingDevice: boolean;
  customSshPubKeyInput: string;
  deletingMultiGroupId: string | null;
  deviceNameInput: string;
  expandedMultiGroupIds: string[];
  generatedSshKey: GeneratedSshKeyPair | null;
  getVpsKeyActivity: (p: VpnProfile) => { isActive: boolean; dataFlowing: boolean; bps: number; isLocalMatch: boolean; handshakeSecs: number | null; activeConns: number; };
  getVpsProfileStableKey: (p: VpnProfile) => string;
  handleApplyVpsTrafficFilter: (options?: { forceZoneUpdate?: boolean; overrideEnabled?: boolean; }) => Promise<void>;
  handleCheckVpsTrafficFilterTarget: () => Promise<void>;
  handleCopyMultiUris: (items: VpnProfile[], groupName: string, keyId: string) => Promise<void>;
  handleCopyUri: (profile: VpnProfile) => Promise<void>;
  handleCreateDeviceKey: () => Promise<void>;
  handleDeleteMultiGroup: (groupId: string | null | undefined, groupName: string, items: VpnProfile[], keyId: string) => Promise<void>;
  handleDeleteProfile: (id: string, fromServerBlock?: boolean) => Promise<void>;
  handleDownloadAwgConf: (profile: VpnProfile) => Promise<void>;
  handleExportEnigmaKeybook: (profile: VpnProfile) => Promise<void>;
  handleExportJson: (profile: VpnProfile) => Promise<void>;
  handleExportMultiJson: (items: VpnProfile[], groupName: string) => Promise<void>;
  handleExportMultiZip: (items: VpnProfile[], groupName: string) => Promise<void>;
  handleFormatVpsFromAdmin: (alsoRemoveLocalProfiles: boolean) => Promise<boolean>;
  handleGenerateSshKey: (options?: { applyToCreds?: boolean; switchAuthMode?: boolean; enableDeployInstall?: boolean; }) => Promise<void>;
  handleImportSshKeyFile: (file: File | null, options?: { applyToCreds?: boolean; switchAuthMode?: boolean; }) => Promise<void>;
  handleInstallSshKeyToVps: (mode: "generated" | "custom_pub") => Promise<void>;
  handleLoadVpsTrafficFilter: (silent?: boolean) => Promise<void>;
  handleLoginVpsAdmin: (silent?: boolean, credsOverride?: VpsCredentials) => Promise<void>;
  handleLogoutVpsAdmin: () => Promise<void>;
  handleManageContainer: (containerId: string, action: "start" | "stop" | "restart" | "delete") => Promise<void>;
  handleOpenQrModal: (profile: VpnProfile) => Promise<void>;
  handleOpenVpsSystemTerminal: () => Promise<void>;
  handleOpenVpsTrafficFilter: () => void;
  handlePinMultiGroupOnPc: (items: VpnProfile[], groupName: string) => Promise<void>;
  handlePinProfileOnPc: (profileId: string) => Promise<void>;
  handleRemoveVpsSshKey: (publicKey: string) => Promise<void>;
  handleReplaceVpsIp: () => Promise<void>;
  handleRunVpsConsoleCmd: (cmdOverride?: string) => Promise<void>;
  handleToggleVpsAntiSleep: () => Promise<void>;
  handleToggleVpsQemuAgent: () => Promise<void>;
  handleToggleVpsSshPasswordAuth: () => Promise<void>;
  handleToggleVpsUfw: () => Promise<void>;
  isLightTheme: boolean;
  isMobilePlatform: boolean;
  isServerProfilePinnedOnPc: (p: VpnProfile) => boolean;
  isVpsAdmin: boolean;
  lastCreatedKeys: { created: VpnProfile[]; skipped: string[]; } | null;
  newKeyIpv6Host: string;
  newKeyUseIpv6: boolean;
  openPopupWindow: (mode: string, profileId?: string | null, submode?: string | null) => Promise<void>;
  profiles: VpnProfile[];
  renderProtocolBadge: (protocol: string, version?: string | null) => React.ReactNode;
  renderVpsKeyLiveBadge: (p: VpnProfile) => React.ReactNode | null;
  replaceIpBusy: boolean;
  replaceIpResult: ReplaceVpsIpResult | null;
  replaceNewIp: string;
  replaceOldIp: string;
  selectContainerAvailableProtocols: (containerId?: string) => void;
  selectedAdminContainerId: string;
  selectedDeviceProtocols: VpsDeviceProtocolId[];
  setConfirmDeleteContainerId: (value: React.SetStateAction<string | null>) => void;
  setCustomSshPubKeyInput: (value: React.SetStateAction<string>) => void;
  setDeviceNameInput: (value: React.SetStateAction<string>) => void;
  setExpandedMultiGroupIds: (value: React.SetStateAction<string[]>) => void;
  setNewKeyIpv6Host: (value: React.SetStateAction<string>) => void;
  setNewKeyUseIpv6: (value: React.SetStateAction<boolean>) => void;
  setReplaceNewIp: (value: React.SetStateAction<string>) => void;
  setReplaceOldIp: (value: React.SetStateAction<string>) => void;
  setSelectedAdminContainerId: (value: React.SetStateAction<string>) => void;
  setSelectedDeviceProtocols: (value: React.SetStateAction<VpsDeviceProtocolId[]>) => void;
  setShowReplaceIpPanel: (value: React.SetStateAction<boolean>) => void;
  setShowSshKeysPanel: (value: React.SetStateAction<boolean>) => void;
  setShowSshPassphrase: (value: React.SetStateAction<boolean>) => void;
  setShowVpsConsolePanel: (value: React.SetStateAction<boolean>) => void;
  setShowVpsPassword: (value: React.SetStateAction<boolean>) => void;
  setSshDisablePassOnInstall: (value: React.SetStateAction<boolean>) => void;
  setSshKeyComment: (value: React.SetStateAction<string>) => void;
  setSshKeyGenPassphrase: (value: React.SetStateAction<string>) => void;
  setVpsAdminView: (value: React.SetStateAction<"containers" | "container_keys" | "new_key" | "traffic_filter">) => void;
  setVpsConsoleEntries: (value: React.SetStateAction<{ id: string; command: string; cwd: string; stdout: string; exitCode: number; error?: string; time: string; }[]>) => void;
  setVpsConsoleHistoryIdx: (value: React.SetStateAction<number>) => void;
  setVpsConsoleInput: (value: React.SetStateAction<string>) => void;
  setVpsCreds: (value: React.SetStateAction<VpsCredentials>) => void;
  setVpsFilterAllowDomainsText: (value: React.SetStateAction<string>) => void;
  setVpsFilterAllowIpsText: (value: React.SetStateAction<string>) => void;
  setVpsFilterBlockDomainsText: (value: React.SetStateAction<string>) => void;
  setVpsFilterBlockIpsText: (value: React.SetStateAction<string>) => void;
  setVpsFilterCheckInput: (value: React.SetStateAction<string>) => void;
  setVpsFilterDraft: (value: React.SetStateAction<VpsTrafficFilterConfig>) => void;
  setVpsLiveMonitor: (value: React.SetStateAction<boolean>) => void;
  showNotice: (type: "success" | "error" | "info", text: string) => void;
  showReplaceIpPanel: boolean;
  showSshKeysPanel: boolean;
  showSshPassphrase: boolean;
  showVpsConsolePanel: boolean;
  showVpsPassword: boolean;
  sshDisablePassOnInstall: boolean;
  sshKeyComment: string;
  sshKeyGenPassphrase: string;
  status: VpnStatus;
  syncedServerProfiles: VpnProfile[];
  toggleDeviceProtocol: (protoKey: VpsDeviceProtocolId) => void;
  vpsAdminView: "containers" | "container_keys" | "new_key" | "traffic_filter";
  vpsAntiSleepBusy: boolean;
  vpsAntiSleepEnabled: boolean;
  vpsBlockRuEnabled: boolean;
  vpsConsoleBusy: boolean;
  vpsConsoleCwd: string;
  vpsConsoleEndRef: React.MutableRefObject<HTMLDivElement | null>;
  vpsConsoleEntries: { id: string; command: string; cwd: string; stdout: string; exitCode: number; error?: string; time: string; }[];
  vpsConsoleHistory: string[];
  vpsConsoleHistoryIdx: number;
  vpsConsoleInput: string;
  vpsContainers: VpsContainerInfo[];
  vpsCreds: VpsCredentials;
  vpsDetectedIpv4: string | null;
  vpsDetectedIpv6: string | null;
  vpsFilterAllowDomainsText: string;
  vpsFilterAllowIpsText: string;
  vpsFilterApplying: boolean;
  vpsFilterBlockDomainsText: string;
  vpsFilterBlockIpsText: string;
  vpsFilterCheckBusy: boolean;
  vpsFilterCheckInput: string;
  vpsFilterCheckResult: VpsTrafficFilterCheckResult | null;
  vpsFilterDraft: VpsTrafficFilterConfig;
  vpsFilterLoading: boolean;
  vpsFilterStatus: VpsTrafficFilterStatus | null;
  vpsFilterUpdatingZones: boolean;
  vpsLiveMonitor: boolean;
  vpsLiveTicking: boolean;
  vpsMultiGroups: VpsMultiProtocolGroup[];
  vpsQemuAgentActive: boolean | null;
  vpsQemuAgentBusy: boolean;
  vpsSshAuthorizedKeys: VpsSshKeyInfo[];
  vpsSshKeysBusy: boolean;
  vpsSshPasswordAuthEnabled: boolean;
  vpsSshRecentLogins: VpsSshLoginEntry[];
  vpsSshSecurityWarnings: string[];
  vpsUfwBusy: boolean;
  vpsUfwEnabled: boolean;
  vpsFormatting: boolean;
}

export const VpsAdminPopup: React.FC<VpsAdminPopupProps> = React.memo(({
  adminLoginLoading,
  buildVpsConfigEntries,
  confirmDeleteContainerId,
  containerBusyId,
  copiedId,
  copiedMultiId,
  creatingDevice,
  customSshPubKeyInput,
  deletingMultiGroupId,
  deviceNameInput,
  expandedMultiGroupIds,
  generatedSshKey,
  getVpsKeyActivity,
  getVpsProfileStableKey,
  handleApplyVpsTrafficFilter,
  handleCheckVpsTrafficFilterTarget,
  handleCopyMultiUris,
  handleCopyUri,
  handleCreateDeviceKey,
  handleDeleteMultiGroup,
  handleDeleteProfile,
  handleDownloadAwgConf,
  handleExportEnigmaKeybook,
  handleExportJson,
  handleExportMultiJson,
  handleExportMultiZip,
  handleFormatVpsFromAdmin,
  handleGenerateSshKey,
  handleImportSshKeyFile,
  handleInstallSshKeyToVps,
  handleLoadVpsTrafficFilter,
  handleLoginVpsAdmin,
  handleLogoutVpsAdmin,
  handleManageContainer,
  handleOpenQrModal,
  handleOpenVpsSystemTerminal,
  handleOpenVpsTrafficFilter,
  handlePinMultiGroupOnPc,
  handlePinProfileOnPc,
  handleRemoveVpsSshKey,
  handleReplaceVpsIp,
  handleRunVpsConsoleCmd,
  handleToggleVpsAntiSleep,
  handleToggleVpsQemuAgent,
  handleToggleVpsSshPasswordAuth,
  handleToggleVpsUfw,
  isLightTheme,
  isMobilePlatform,
  isServerProfilePinnedOnPc,
  isVpsAdmin,
  lastCreatedKeys,
  newKeyIpv6Host,
  newKeyUseIpv6,
  openPopupWindow,
  profiles,
  renderProtocolBadge,
  renderVpsKeyLiveBadge,
  replaceIpBusy,
  replaceIpResult,
  replaceNewIp,
  replaceOldIp,
  selectContainerAvailableProtocols,
  selectedAdminContainerId,
  selectedDeviceProtocols,
  setConfirmDeleteContainerId,
  setCustomSshPubKeyInput,
  setDeviceNameInput,
  setExpandedMultiGroupIds,
  setNewKeyIpv6Host,
  setNewKeyUseIpv6,
  setReplaceNewIp,
  setReplaceOldIp,
  setSelectedAdminContainerId,
  setSelectedDeviceProtocols,
  setShowReplaceIpPanel,
  setShowSshKeysPanel,
  setShowSshPassphrase,
  setShowVpsConsolePanel,
  setShowVpsPassword,
  setSshDisablePassOnInstall,
  setSshKeyComment,
  setSshKeyGenPassphrase,
  setVpsAdminView,
  setVpsConsoleEntries,
  setVpsConsoleHistoryIdx,
  setVpsConsoleInput,
  setVpsCreds,
  setVpsFilterAllowDomainsText,
  setVpsFilterAllowIpsText,
  setVpsFilterBlockDomainsText,
  setVpsFilterBlockIpsText,
  setVpsFilterCheckInput,
  setVpsFilterDraft,
  setVpsLiveMonitor,
  showNotice,
  showReplaceIpPanel,
  showSshKeysPanel,
  showSshPassphrase,
  showVpsConsolePanel,
  showVpsPassword,
  sshDisablePassOnInstall,
  sshKeyComment,
  sshKeyGenPassphrase,
  status,
  syncedServerProfiles,
  toggleDeviceProtocol,
  vpsAdminView,
  vpsAntiSleepBusy,
  vpsAntiSleepEnabled,
  vpsBlockRuEnabled,
  vpsConsoleBusy,
  vpsConsoleCwd,
  vpsConsoleEndRef,
  vpsConsoleEntries,
  vpsConsoleHistory,
  vpsConsoleHistoryIdx,
  vpsConsoleInput,
  vpsContainers,
  vpsCreds,
  vpsDetectedIpv4,
  vpsDetectedIpv6,
  vpsFilterAllowDomainsText,
  vpsFilterAllowIpsText,
  vpsFilterApplying,
  vpsFilterBlockDomainsText,
  vpsFilterBlockIpsText,
  vpsFilterCheckBusy,
  vpsFilterCheckInput,
  vpsFilterCheckResult,
  vpsFilterDraft,
  vpsFilterLoading,
  vpsFilterStatus,
  vpsFilterUpdatingZones,
  vpsLiveMonitor,
  vpsLiveTicking,
  vpsMultiGroups,
  vpsQemuAgentActive,
  vpsQemuAgentBusy,
  vpsSshAuthorizedKeys,
  vpsSshKeysBusy,
  vpsSshPasswordAuthEnabled,
  vpsSshRecentLogins,
  vpsSshSecurityWarnings,
  vpsUfwBusy,
  vpsUfwEnabled,
  vpsFormatting,
}) => {
  const [showFormatVpsPanel, setShowFormatVpsPanel] = React.useState(false);
  const [formatVpsConfirmed, setFormatVpsConfirmed] = React.useState(false);
  const [formatVpsRemoveLocal, setFormatVpsRemoveLocal] = React.useState(false);

  React.useEffect(() => {
    setShowFormatVpsPanel(false);
    setFormatVpsConfirmed(false);
    setFormatVpsRemoveLocal(false);
  }, [isVpsAdmin, vpsCreds.host]);

  return (
          (!isVpsAdmin ? (
            <div className="flex-1 overflow-y-auto px-4 pb-4 pt-1 space-y-3.5 custom-scrollbar min-w-0 w-full">
              <div className="flex items-center gap-3 pb-0.5">
                <div className="w-9 h-9 rounded-xl bg-cyan-500/14 flex items-center justify-center text-cyan-400 shrink-0">
                  <ShieldCheck className="w-5 h-5" />
                </div>
                <div className="min-w-0">
                  <h3 className="text-[13px] font-bold text-white leading-tight">
                    Подключение к VPS по SSH
                  </h3>
                  <p className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                    Войдите по SSH для управления контейнерами, существующими ключами и создания новых конфигов.
                  </p>
                </div>
              </div>

                  <div className="grid grid-cols-3 gap-2.5">
                    <div className="col-span-2">
                      <label className="block text-[11px] text-slate-400 mb-1">IP-адрес (IPv4 / IPv6) или домен</label>
                      <input
                        type="text"
                        placeholder="185.x.x.x или 2a01:4f8:..."
                        value={vpsCreds.host}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, host: e.target.value })}
                        className="w-full px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white font-mono focus:outline-none select-text transition"
                      />
                    </div>
                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">Порт SSH</label>
                      <input
                        type="number"
                        value={vpsCreds.ssh_port}
                        onChange={(e) =>
                          setVpsCreds({ ...vpsCreds, ssh_port: Number(e.target.value) || 22 })
                        }
                        className="w-full px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white focus:outline-none select-text transition"
                      />
                    </div>
                  </div>

                  <div className="space-y-2.5">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[11px] text-slate-400">Способ входа SSH</span>
                      <div className="inline-flex p-0.5 rounded-xl nv-stats-strip gap-0.5">
                        <button
                          type="button"
                          onClick={() => setVpsCreds({ ...vpsCreds, ssh_auth_mode: "password" })}
                          className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold cursor-pointer nv-seg-btn ${
                            vpsCreds.ssh_auth_mode !== "key" ? "is-active" : ""
                          }`}
                        >
                          По паролю
                        </button>
                        <button
                          type="button"
                          onClick={() => setVpsCreds({ ...vpsCreds, ssh_auth_mode: "key" })}
                          className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold cursor-pointer flex items-center gap-1 nv-seg-btn ${
                            vpsCreds.ssh_auth_mode === "key" ? "is-active" : ""
                          }`}
                        >
                          <Key className="w-3 h-3" />
                          <span>По SSH-ключу</span>
                        </button>
                      </div>
                    </div>

                    {vpsCreds.ssh_auth_mode !== "key" ? (
                      <div className="grid grid-cols-2 gap-2.5">
                        <div>
                          <label className="block text-[11px] text-slate-400 mb-1">Логин SSH</label>
                          <input
                            type="text"
                            value={vpsCreds.username}
                            onChange={(e) => setVpsCreds({ ...vpsCreds, username: e.target.value })}
                            className="w-full px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white focus:outline-none select-text transition"
                          />
                        </div>
                        <div>
                          <label className="block text-[11px] text-slate-400 mb-1">Пароль root / SSH</label>
                          <div className="relative">
                            <input
                              type={showVpsPassword ? "text" : "password"}
                              placeholder="••••••••••••"
                              value={vpsCreds.password}
                              onChange={(e) => setVpsCreds({ ...vpsCreds, password: e.target.value })}
                              onKeyDown={(e) => {
                                if (e.key === "Enter" && !adminLoginLoading) {
                                  void handleLoginVpsAdmin();
                                }
                              }}
                              autoFocus
                              className="w-full pl-3 pr-8 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white focus:outline-none select-text transition"
                            />
                            <button
                              type="button"
                              onClick={() => setShowVpsPassword(!showVpsPassword)}
                              className="absolute right-2.5 top-2.5 text-slate-400 hover:text-slate-200 cursor-pointer"
                            >
                              {showVpsPassword ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                            </button>
                          </div>
                        </div>
                      </div>
                    ) : (
                      <div className="space-y-2">
                        <div className="grid grid-cols-2 gap-2.5">
                          <div>
                            <label className="block text-[11px] text-slate-400 mb-1">Логин SSH</label>
                            <input
                              type="text"
                              value={vpsCreds.username}
                              onChange={(e) => setVpsCreds({ ...vpsCreds, username: e.target.value })}
                              className="w-full px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white focus:outline-none select-text transition"
                            />
                          </div>
                          <div>
                            <label className="block text-[11px] text-slate-400 mb-1">Passphrase (опционально)</label>
                            <div className="relative">
                              <input
                                type={showSshPassphrase ? "text" : "password"}
                                placeholder="Если ключ зашифрован"
                                value={vpsCreds.ssh_key_passphrase || ""}
                                onChange={(e) =>
                                  setVpsCreds({ ...vpsCreds, ssh_key_passphrase: e.target.value })
                                }
                                onKeyDown={(e) => {
                                  if (e.key === "Enter" && !adminLoginLoading) {
                                    void handleLoginVpsAdmin();
                                  }
                                }}
                                className="w-full pl-3 pr-8 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs text-white focus:outline-none select-text transition"
                              />
                              <button
                                type="button"
                                onClick={() => setShowSshPassphrase(!showSshPassphrase)}
                                className="absolute right-2.5 top-2.5 text-slate-400 hover:text-slate-200 cursor-pointer"
                              >
                                {showSshPassphrase ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                              </button>
                            </div>
                          </div>
                        </div>
                        <div className="space-y-1.5">
                          <div className="flex items-center justify-between gap-2 flex-wrap">
                            <label className="text-[11px] text-slate-400">Приватный SSH-ключ</label>
                            <div className="flex items-center gap-1.5">
                              <label className="h-7 px-2.5 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer">
                                <Upload className="w-3 h-3" />
                                <span>Загрузить файл</span>
                                <input
                                  type="file"
                                  className="hidden"
                                  onChange={(e) => {
                                    const f = e.target.files?.[0] || null;
                                    e.target.value = "";
                                    void handleImportSshKeyFile(f, {
                                      applyToCreds: true,
                                      switchAuthMode: true,
                                    });
                                  }}
                                />
                              </label>
                              {Boolean((vpsCreds.ssh_private_key || "").trim()) && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    downloadTextFile("id_ed25519", vpsCreds.ssh_private_key || "")
                                  }
                                  className="h-7 px-2.5 rounded-lg bg-emerald-500/14 hover:bg-emerald-500/24 text-[10.5px] font-semibold text-emerald-300 flex items-center gap-1 cursor-pointer transition"
                                  title="Скачать текущий приватный ключ"
                                >
                                  <Download className="w-3 h-3" />
                                  <span>Скачать</span>
                                </button>
                              )}
                            </div>
                          </div>
                          <textarea
                            rows={3}
                            placeholder={
                              vpsCreds.has_saved_ssh_key
                                ? "🔒 Сохранённый SSH-ключ защищён Windows DPAPI (вставьте новый ключ только если хотите заменить)"
                                : "-----BEGIN OPENSSH PRIVATE KEY-----\n...\n-----END OPENSSH PRIVATE KEY-----"
                            }
                            value={vpsCreds.ssh_private_key || ""}
                            onChange={(e) =>
                              setVpsCreds({ ...vpsCreds, ssh_private_key: e.target.value })
                            }
                            className="w-full p-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-[11px] font-mono text-cyan-200 focus:outline-none select-text resize-none transition"
                          />
                        </div>
                      </div>
                    )}
                  </div>

                  {/* Route SSH through active VPN tunnel (bypass ISP IP blocks & split tunneling) */}
                  <div className="space-y-2">
                    {(() => {
                      const useAutoVpn = (vpsCreds.ssh_proxy || "").trim().toLowerCase() === "auto_vpn";
                      const customProxyVal = useAutoVpn ? "" : vpsCreds.ssh_proxy || "";
                      return (
                        <>
                          <div
                            onClick={() =>
                              setVpsCreds({
                                ...vpsCreds,
                                ssh_proxy: useAutoVpn ? "" : "auto_vpn",
                              })
                            }
                            className="p-2.5 px-3 rounded-xl nv-key-row cursor-pointer flex items-center justify-between gap-2.5"
                          >
                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5 flex-wrap">
                                <span className="text-[11.5px] font-bold text-white">
                                  Через активный VPN-туннель
                                </span>
                                {status.connected && (
                                  <span className="text-[9.5px] px-1.5 py-0.5 rounded-full bg-emerald-500/16 text-emerald-300 font-semibold whitespace-nowrap">
                                    VPN активен
                                  </span>
                                )}
                              </div>
                              <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                                Прямое SSH-подключение через активный VPN-туннель
                              </div>
                            </div>
                            <div
                              className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center ${
                                useAutoVpn ? "theme-toggle-on" : "nv-toggle-track"
                              }`}
                            >
                              <div
                                className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                                  useAutoVpn ? "translate-x-4" : "translate-x-0"
                                }`}
                              />
                            </div>
                          </div>

                          {!useAutoVpn && (
                            <input
                              type="text"
                              placeholder="Или прокси стороннего VPN (например socks5://127.0.0.1:10808)"
                              value={customProxyVal}
                              onChange={(e) =>
                                setVpsCreds({ ...vpsCreds, ssh_proxy: e.target.value })
                              }
                              className="w-full px-3 py-1.5 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-[11px] font-mono text-slate-200 placeholder-slate-500 focus:outline-none select-text transition"
                            />
                          )}
                        </>
                      );
                    })()}
                  </div>

                  <div className="flex items-center gap-2 pt-0.5">
                    <button
                      type="button"
                      onClick={() => void handleLoginVpsAdmin()}
                      disabled={adminLoginLoading}
                      className="flex-1 py-2.5 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-50 text-xs font-bold text-white shadow-md shadow-cyan-500/20 flex items-center justify-center gap-2 transition cursor-pointer keep-white"
                    >
                      {adminLoginLoading ? (
                        <RefreshCw className="w-4 h-4 animate-spin" />
                      ) : (
                        <Lock className="w-4 h-4" />
                      )}
                      <span>{adminLoginLoading ? "Подключение по SSH..." : "Войти в управление VPS"}</span>
                    </button>
                  </div>

                  <div className="pt-2 border-t border-white/6 space-y-2">
                    <button
                      type="button"
                      onClick={() => {
                        const next = !showReplaceIpPanel;
                        setShowReplaceIpPanel(next);
                        if (next && !replaceOldIp.trim()) {
                          const firstSrv = profiles[0]?.server || vpsCreds.host || "";
                          if (firstSrv) setReplaceOldIp(firstSrv);
                        }
                      }}
                      className="w-full py-2 px-3 rounded-xl nv-tonal-btn text-[11px] font-semibold text-indigo-300 flex items-center justify-center gap-1.5 cursor-pointer"
                    >
                      <Edit3 className="w-3.5 h-3.5" />
                      <span>
                        {showReplaceIpPanel
                          ? "Скрыть массовую замену IP"
                          : "Сменился IP у VPS? Заменить IP на всех созданных конфигах"}
                      </span>
                    </button>

                    {showReplaceIpPanel && (() => {
                      const uniqueServers = Array.from(
                        new Set(profiles.map((p) => (p.server || "").trim()).filter(Boolean))
                      );
                      return (
                        <div className="p-3 rounded-xl bg-[#0b101d] border border-indigo-500/35 space-y-2.5">
                          <div className="text-[11px] text-slate-300 leading-snug">
                            Обновляет IP/домен во всех профилях, URI-ссылках и сохранённых данных VPS без пересоздания контейнеров.
                          </div>
                          <div>
                            <label className="block text-[10px] text-slate-400 mb-1">Старый IP / хост</label>
                            <input
                              type="text"
                              placeholder="Старый IPv4 / IPv6 / домен"
                              value={replaceOldIp}
                              onChange={(e) => setReplaceOldIp(e.target.value)}
                              className="w-full px-2.5 py-1.5 rounded-lg bg-[#111827] border border-slate-700 text-xs text-white font-mono focus:border-indigo-500 focus:outline-none select-text"
                            />
                            {uniqueServers.length > 0 && (
                              <div className="flex flex-wrap gap-1 mt-1.5">
                                {uniqueServers.slice(0, 6).map((srv) => (
                                  <button
                                    key={srv}
                                    type="button"
                                    onClick={() => setReplaceOldIp(srv)}
                                    className="px-1.5 py-0.5 rounded bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[10px] font-mono text-slate-300 cursor-pointer"
                                  >
                                    {srv}
                                  </button>
                                ))}
                              </div>
                            )}
                          </div>
                          <div>
                            <label className="block text-[10px] text-slate-400 mb-1">Новый IP / хост (IPv4, IPv6 или домен)</label>
                            <input
                              type="text"
                              placeholder="Новый IPv4 / IPv6 / домен"
                              value={replaceNewIp}
                              onChange={(e) => setReplaceNewIp(e.target.value)}
                              className="w-full px-2.5 py-1.5 rounded-lg bg-[#111827] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none select-text"
                            />
                          </div>
                          <button
                            type="button"
                            onClick={() => void handleReplaceVpsIp()}
                            disabled={replaceIpBusy}
                            className="w-full py-2 px-3 rounded-xl bg-gradient-to-r from-indigo-600 to-cyan-600 hover:from-indigo-500 hover:to-cyan-500 disabled:opacity-50 text-xs font-bold text-white cursor-pointer keep-white"
                          >
                            {replaceIpBusy ? "Обновление конфигов..." : "Заменить IP на всех конфигах"}
                          </button>
                          {replaceIpResult && (
                            <div className="p-2 rounded-lg bg-emerald-950/40 border border-emerald-500/35 text-[11px] text-emerald-300">
                              {replaceIpResult.message}
                            </div>
                          )}
                        </div>
                      );
                    })()}
                  </div>
            </div>
          ) : (
            <div className="flex-1 flex flex-col overflow-hidden p-4 space-y-3 custom-scrollbar min-w-0 w-full">
                {/* Connected VPS Banner — Modern Borderless Dashboard Style */}
                {(() => {
                  const totalActiveKeys = syncedServerProfiles.filter(
                    (p) => getVpsKeyActivity(p).isActive
                  ).length;
                  const totalFlowingKeys = syncedServerProfiles.filter(
                    (p) => getVpsKeyActivity(p).dataFlowing
                  ).length;
                  return (
                    <div className="p-3.5 rounded-2xl nv-vps-card space-y-3 shrink-0 min-w-0 w-full">
                      {/* Top Row: Server Identity + Primary Session Actions */}
                      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 min-w-0">
                        <div className="flex items-center gap-3 min-w-0 flex-1">
                          <div className="w-10 h-10 rounded-xl bg-emerald-500/12 flex items-center justify-center text-emerald-400 shrink-0">
                            <Server className="w-4.5 h-4.5" />
                          </div>
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2 min-w-0 flex-wrap">
                              <span className="text-[13px] font-bold text-white font-mono truncate">
                                {vpsCreds.username || "root"}@{formatHostPort(vpsCreds.host, vpsCreds.ssh_port)}
                              </span>
                              <span className="inline-flex items-center gap-1.5 text-[10px] px-2 py-0.5 rounded-full bg-emerald-500/14 text-emerald-300 font-semibold whitespace-nowrap shrink-0">
                                <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.9)]" />
                                SSH Активен
                              </span>
                              {totalActiveKeys > 0 && (
                                <span
                                  className="inline-flex items-center gap-1.5 text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/14 text-cyan-300 font-semibold whitespace-nowrap shrink-0"
                                  title={
                                    totalFlowingKeys > 0
                                      ? `Через ${totalFlowingKeys} ключ(ей) прямо сейчас идут данные`
                                      : `Активных ключей на сервере: ${totalActiveKeys}`
                                  }
                                >
                                  <span className="relative flex h-1.5 w-1.5 shrink-0 items-center justify-center">
                                    {totalFlowingKeys > 0 && (
                                      <span className="animate-ping absolute inline-flex h-2.5 w-2.5 rounded-full bg-cyan-400 opacity-70" />
                                    )}
                                    <span className="relative inline-flex rounded-full h-1.5 w-1.5 bg-cyan-400" />
                                  </span>
                                  Активно: {totalActiveKeys}
                                </span>
                              )}
                            </div>

                            <div className="text-[11px] text-slate-400 flex flex-wrap items-center gap-x-2 gap-y-1 mt-1">
                              <span>
                                Контейнеров: <b className="text-slate-200">{vpsContainers.length}</b>
                              </span>
                              <span className="text-slate-600">•</span>
                              <span>
                                Ключей: <b className="text-slate-200">{buildVpsConfigEntries(syncedServerProfiles).length}</b>
                              </span>
                              {vpsDetectedIpv4 && (
                                <button
                                  type="button"
                                  onClick={() => {
                                    void navigator.clipboard.writeText(vpsDetectedIpv4).catch(() => {});
                                    showNotice("info", `IPv4 скопирован: ${vpsDetectedIpv4}`);
                                  }}
                                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg nv-tonal-btn text-[10px] font-mono text-cyan-300 cursor-pointer"
                                  title="Публичный IPv4 VPS (нажмите, чтобы скопировать)"
                                >
                                  <span>{vpsDetectedIpv4}</span>
                                  <Copy className="w-2.5 h-2.5 opacity-60" />
                                </button>
                              )}
                              {vpsDetectedIpv6 && (
                                <button
                                  type="button"
                                  onClick={() => {
                                    void navigator.clipboard.writeText(vpsDetectedIpv6).catch(() => {});
                                    showNotice("info", `IPv6 скопирован: ${vpsDetectedIpv6}`);
                                  }}
                                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg nv-tonal-btn text-[10px] font-mono text-indigo-300 cursor-pointer"
                                  title="Публичный IPv6 VPS (нажмите, чтобы скопировать)"
                                >
                                  <span>IPv6: {vpsDetectedIpv6}</span>
                                  <Copy className="w-2.5 h-2.5 opacity-60" />
                                </button>
                              )}
                            </div>
                          </div>
                        </div>

                        <div className="flex items-center gap-1.5 shrink-0 flex-wrap">
                          <button
                            type="button"
                            onClick={() => void openPopupWindow("vps")}
                            className="px-3 py-1.5 rounded-xl bg-emerald-500/16 hover:bg-emerald-500/26 text-[11px] font-semibold text-emerald-300 flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap"
                            title="Развернуть новый изолированный контейнер на этом или другом VPS"
                          >
                            <Plus className="w-3.5 h-3.5 shrink-0" />
                            <span>Новый контейнер</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void handleLoginVpsAdmin()}
                            disabled={adminLoginLoading}
                            className="px-2.5 py-1.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer disabled:opacity-50 whitespace-nowrap"
                            title="Обновить состояние контейнеров, ключей и активности с VPS"
                          >
                            <RefreshCw className={`w-3.5 h-3.5 shrink-0 ${adminLoginLoading ? "animate-spin" : ""}`} />
                            <span>Обновить</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => void handleLogoutVpsAdmin()}
                            className="px-2.5 py-1.5 rounded-xl bg-rose-500/12 hover:bg-rose-500/22 text-[11px] font-semibold text-rose-300 flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap"
                            title="Завершить сессию администрирования"
                          >
                            <LogOut className="w-3.5 h-3.5 shrink-0" />
                            <span>Выйти</span>
                          </button>
                        </div>
                      </div>

                      {/* Bottom Unified Toolbar Strip: Server Toggles & Utilities */}
                      <div className="nv-stats-strip rounded-xl p-1.5 flex items-center flex-wrap gap-1">
                        <button
                          type="button"
                          onClick={() => void handleToggleVpsAntiSleep()}
                          disabled={vpsAntiSleepBusy}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50 whitespace-nowrap ${
                            vpsAntiSleepEnabled ? "is-on" : "is-warn"
                          }`}
                          title={
                            vpsAntiSleepEnabled
                              ? "Фоновый анти-слип на VPS активен (keepalive 35с + защита от swap). Нажмите для отключения."
                              : "Установить и включить лёгкий фоновый анти-слип на этом VPS (ARP/UDP keepalive 35с + защита от swap)."
                          }
                        >
                          <Zap className={`w-3.5 h-3.5 shrink-0 ${vpsAntiSleepBusy ? "animate-pulse" : ""}`} />
                          <span>
                            {vpsAntiSleepBusy
                              ? "Применение..."
                              : vpsAntiSleepEnabled
                                ? "Анти-слип"
                                : "Анти-слип: ВЫКЛ"}
                          </span>
                          {!vpsAntiSleepBusy && vpsAntiSleepEnabled && (
                            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0" />
                          )}
                        </button>

                        <button
                          type="button"
                          onClick={() => void handleToggleVpsUfw()}
                          disabled={vpsUfwBusy}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50 whitespace-nowrap ${
                            vpsUfwEnabled ? "is-on" : ""
                          }`}
                          title={
                            vpsUfwEnabled
                              ? "Фаервол UFW активен: открыты только SSH и порты контейнеров VPN. Нажмите для отключения."
                              : "Включить автоматический фаервол UFW (закроет все входящие порты, кроме SSH и активных портов VPN)."
                          }
                        >
                          <ShieldCheck className={`w-3.5 h-3.5 shrink-0 ${vpsUfwBusy ? "animate-pulse" : ""}`} />
                          <span>
                            {vpsUfwBusy
                              ? "UFW..."
                              : vpsUfwEnabled
                                ? "UFW"
                                : "UFW: ВЫКЛ"}
                          </span>
                          {!vpsUfwBusy && vpsUfwEnabled && (
                            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0" />
                          )}
                        </button>

                        <button
                          type="button"
                          onClick={handleOpenVpsTrafficFilter}
                          disabled={vpsFilterApplying || vpsFilterUpdatingZones}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50 whitespace-nowrap ${
                            vpsAdminView === "traffic_filter"
                              ? "is-open"
                              : vpsBlockRuEnabled
                                ? "is-on"
                                : ""
                          }`}
                          title="Открыть раздел «Фильтр трафика»: ipset/iptables, GeoIP, домены и исключения"
                        >
                          <ShieldAlert
                            className={`w-3.5 h-3.5 shrink-0 ${
                              vpsFilterApplying || vpsFilterUpdatingZones ? "animate-pulse" : ""
                            }`}
                          />
                          <span>
                            {vpsBlockRuEnabled ? "Фильтр трафика" : "Фильтр: ВЫКЛ"}
                          </span>
                          {vpsBlockRuEnabled && (
                            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0" />
                          )}
                        </button>

                        <button
                          type="button"
                          onClick={() => void handleToggleVpsQemuAgent()}
                          disabled={vpsQemuAgentBusy || vpsQemuAgentActive === null}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 whitespace-nowrap disabled:opacity-50 ${
                            vpsQemuAgentActive === null
                              ? "cursor-default"
                              : "cursor-pointer"
                          } ${
                            vpsQemuAgentActive === false
                              ? "is-on"
                              : vpsQemuAgentActive === true
                                ? "is-danger"
                                : ""
                          }`}
                          title={
                            vpsQemuAgentActive === true
                              ? "qemu-guest-agent активен — панель хостера может выполнять команды и добавлять SSH-ключи. Нажмите, чтобы остановить и замаскировать службу."
                              : vpsQemuAgentActive === false
                                ? "qemu-guest-agent остановлен и замаскирован (guest-exec заблокирован). Нажмите, чтобы включить обратно."
                                : "qemu-guest-agent не установлен на этом VPS."
                          }
                        >
                          {vpsQemuAgentActive === true ? (
                            <ShieldAlert className={`w-3.5 h-3.5 shrink-0 ${isLightTheme ? "text-rose-600" : "text-rose-400"} ${vpsQemuAgentBusy ? "animate-pulse" : ""}`} />
                          ) : (
                            <ShieldCheck className={`w-3.5 h-3.5 shrink-0 ${vpsQemuAgentBusy ? "animate-pulse" : ""}`} />
                          )}
                          <span>
                            {vpsQemuAgentBusy
                              ? "QEMU..."
                              : vpsQemuAgentActive === true
                                ? "QEMU-агент: ВКЛ"
                                : vpsQemuAgentActive === false
                                  ? "QEMU-агент: ВЫКЛ"
                                  : "QEMU-агент: нет"}
                          </span>
                          {!vpsQemuAgentBusy && vpsQemuAgentActive === false && (
                            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 shrink-0" />
                          )}
                          {!vpsQemuAgentBusy && vpsQemuAgentActive === true && (
                            <span className="w-1.5 h-1.5 rounded-full bg-rose-500 shrink-0" />
                          )}
                        </button>

                        <span className="hidden sm:inline-block w-px h-4 bg-white/10 mx-1" />

                        <button
                          type="button"
                          onClick={() => setShowSshKeysPanel((v) => !v)}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer whitespace-nowrap ${
                            showSshKeysPanel
                              ? "is-open"
                              : !vpsSshPasswordAuthEnabled
                                ? "is-on"
                                : ""
                          }`}
                          title={
                            !vpsSshPasswordAuthEnabled
                              ? `SSH-ключи (${vpsSshAuthorizedKeys.length}): вход по паролю отключён, работает только вход по ключу`
                              : `Управление SSH-ключами на VPS (установлено: ${vpsSshAuthorizedKeys.length}, вход по паролю включён)`
                          }
                        >
                          <Key className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            SSH-ключи ({vpsSshAuthorizedKeys.length})
                            {!vpsSshPasswordAuthEnabled ? " • Ключ" : ""}
                          </span>
                        </button>

                        <button
                          type="button"
                          onClick={() => {
                            const next = !showReplaceIpPanel;
                            setShowReplaceIpPanel(next);
                            if (next) {
                              if (!replaceOldIp.trim()) {
                                const otherServer = profiles
                                  .map((p) => (p.server || "").trim())
                                  .find((s) => s && s !== vpsCreds.host.trim());
                                setReplaceOldIp(otherServer || vpsCreds.host.trim());
                              }
                              if (!replaceNewIp.trim() && vpsDetectedIpv4 && vpsDetectedIpv4 !== replaceOldIp.trim()) {
                                setReplaceNewIp(vpsDetectedIpv4);
                              }
                            }
                          }}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer whitespace-nowrap ${
                            showReplaceIpPanel ? "is-open" : ""
                          }`}
                          title="Массово заменить IP-адрес VPS на всех созданных конфигах без пересоздания контейнеров"
                        >
                          <Edit3 className="w-3.5 h-3.5 shrink-0" />
                          <span>Сменить IP</span>
                        </button>

                        <button
                          type="button"
                          onClick={() => setShowVpsConsolePanel((v) => !v)}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer whitespace-nowrap ${
                            showVpsConsolePanel ? "is-on" : ""
                          }`}
                          title="Открыть SSH-консоль сервера"
                        >
                          <Terminal className="w-3.5 h-3.5 shrink-0" />
                          <span>Консоль</span>
                        </button>

                        <button
                          type="button"
                          onClick={() => {
                            setShowFormatVpsPanel((v) => {
                              const next = !v;
                              if (!next) {
                                setFormatVpsConfirmed(false);
                              }
                              return next;
                            });
                          }}
                          disabled={vpsFormatting}
                          className={`nv-vps-tool-btn px-2.5 py-1.5 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-50 whitespace-nowrap ${
                            showFormatVpsPanel ? "is-danger-active" : "is-danger"
                          }`}
                          title="Форматировать VPS до состояния нового (удалить все контейнеры VPN, ключи, правила фаервола и службы NeuroVeil)"
                        >
                          <RotateCcw className={`w-3.5 h-3.5 shrink-0 ${vpsFormatting ? "animate-spin" : ""}`} />
                          <span>{vpsFormatting ? "Сброс VPS..." : "Сбросить VPS"}</span>
                        </button>
                      </div>
                    </div>
                  );
                })()}

                {/* Inline VPS Factory Format Confirmation Panel */}
                {showFormatVpsPanel && (
                  <div className="p-3.5 rounded-2xl nv-vps-danger-panel space-y-3 shrink-0">
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex items-start gap-2.5 min-w-0">
                        <div className={`w-8 h-8 rounded-xl border flex items-center justify-center shrink-0 mt-0.5 ${isLightTheme ? "bg-rose-100 border-rose-300" : "bg-rose-500/20 border-rose-500/40"}`}>
                          <ShieldAlert className={`w-4 h-4 ${isLightTheme ? "text-rose-600" : "text-rose-400"}`} />
                        </div>
                        <div className="min-w-0">
                          <div className={`text-xs font-bold ${isLightTheme ? "text-rose-900" : "text-rose-200"}`}>
                            Форматирование VPS до состояния нового ({vpsCreds.host || "VPS"})
                          </div>
                          <div className={`text-[11px] mt-0.5 leading-snug ${isLightTheme ? "text-rose-950/85" : "text-rose-100/80"}`}>
                            Будут полностью удалены все контейнеры и ключи NeuroVeil, <b>sing-box</b>, <b>Veil / Obscure / Hydra</b>, правила портов NeuroVeil (<b>UFW</b>, <b>ipset/iptables</b>), фильтр трафика, <b>Анти-слип</b>, конфиги и логи.
                          </div>
                          <div className={`text-[10.5px] mt-1 ${isLightTheme ? "text-emerald-700 font-medium" : "text-emerald-300/90"}`}>
                            SSH-доступ (порт, пароль и SSH-ключи), пользовательские службы и ОС сохраняются — сервер сразу готов к чистому деплою.
                          </div>
                        </div>
                      </div>
                      <button
                        type="button"
                        disabled={vpsFormatting}
                        onClick={() => {
                          setShowFormatVpsPanel(false);
                          setFormatVpsConfirmed(false);
                        }}
                        className={`text-xs px-2 py-0.5 rounded-lg cursor-pointer disabled:opacity-50 shrink-0 ${isLightTheme ? "text-rose-700 hover:text-rose-950 bg-rose-200/70" : "text-slate-400 hover:text-white bg-slate-800/80"}`}
                      >
                        ✕
                      </button>
                    </div>

                    <div className={`space-y-2 pt-1.5 border-t ${isLightTheme ? "border-rose-300/70" : "border-rose-500/20"}`}>
                      <label className={`flex items-start gap-2 text-[11px] cursor-pointer select-none ${isLightTheme ? "text-slate-800" : "text-slate-200"}`}>
                        <input
                          type="checkbox"
                          checked={formatVpsRemoveLocal}
                          disabled={vpsFormatting}
                          onChange={(e) => setFormatVpsRemoveLocal(e.target.checked)}
                          className="mt-0.5 accent-rose-500"
                        />
                        <span>Также удалить локальные профили этого VPS из списка клиента</span>
                      </label>

                      <label className={`flex items-start gap-2 text-[11px] font-semibold cursor-pointer select-none ${isLightTheme ? "text-rose-900" : "text-rose-200"}`}>
                        <input
                          type="checkbox"
                          checked={formatVpsConfirmed}
                          disabled={vpsFormatting}
                          onChange={(e) => setFormatVpsConfirmed(e.target.checked)}
                          className="mt-0.5 accent-rose-500"
                        />
                        <span>
                          Подтверждаю полное удаление всех VPN-контейнеров, ключей и настроек на сервере{" "}
                          <code className={`font-mono ${isLightTheme ? "text-rose-700" : "text-rose-300"}`}>{vpsCreds.host || "VPS"}</code>
                        </span>
                      </label>
                    </div>

                    <div className="flex items-center justify-end gap-2 pt-1">
                      <button
                        type="button"
                        disabled={vpsFormatting}
                        onClick={() => {
                          setShowFormatVpsPanel(false);
                          setFormatVpsConfirmed(false);
                        }}
                        className={`px-3.5 py-1.5 rounded-xl disabled:opacity-50 text-xs font-semibold cursor-pointer transition ${isLightTheme ? "bg-slate-200 hover:bg-slate-300 text-slate-800" : "bg-slate-800 hover:bg-slate-700 text-slate-200"}`}
                      >
                        Отмена
                      </button>
                      <button
                        type="button"
                        disabled={!formatVpsConfirmed || vpsFormatting}
                        onClick={async () => {
                          const ok = await handleFormatVpsFromAdmin(formatVpsRemoveLocal);
                          if (ok) {
                            setFormatVpsConfirmed(false);
                            setShowFormatVpsPanel(false);
                          }
                        }}
                        className="px-4 py-1.5 rounded-xl bg-rose-600 hover:bg-rose-500 disabled:opacity-45 disabled:cursor-not-allowed text-xs font-bold text-white shadow-md shadow-rose-600/25 flex items-center gap-1.5 cursor-pointer transition keep-white"
                      >
                        <Trash2 className="w-3.5 h-3.5 shrink-0" />
                        <span>{vpsFormatting ? "Форматирование..." : "Форматировать VPS"}</span>
                      </button>
                    </div>
                  </div>
                )}

                {/* Inline VPS SSH Console Panel */}
                {showVpsConsolePanel && (
                  <div className="p-3.5 rounded-2xl bg-[#090e1a] border border-emerald-500/35 space-y-2.5 shrink-0">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2 min-w-0">
                        <Terminal className="w-4 h-4 text-emerald-400 shrink-0" />
                        <span className="text-xs font-bold text-emerald-200 truncate">
                          SSH-консоль: {vpsCreds.username || "root"}@{formatHostPort(vpsCreds.host, vpsCreds.ssh_port)}
                        </span>
                        <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-slate-800/90 text-slate-300 border border-slate-700 truncate max-w-[160px]">
                          {vpsConsoleCwd}
                        </span>
                      </div>
                      <div className="flex items-center gap-1.5 flex-wrap">
                        {!isMobilePlatform && (
                          <button
                            type="button"
                            onClick={() => void handleOpenVpsSystemTerminal()}
                            className="px-2.5 py-1 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/35 text-[10.5px] font-semibold text-cyan-200 flex items-center gap-1 cursor-pointer transition"
                            title="Открыть интерактивную SSH-сессию в системном терминале (Windows Terminal / CMD / Terminal)"
                          >
                            <ExternalLink className="w-3 h-3" />
                            <span>Системный терминал</span>
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => setVpsConsoleEntries([])}
                          disabled={vpsConsoleEntries.length === 0}
                          className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[10.5px] text-slate-300 disabled:opacity-40 cursor-pointer transition"
                        >
                          Очистить
                        </button>
                        <button
                          type="button"
                          onClick={() => setShowVpsConsolePanel(false)}
                          className="text-xs text-slate-400 hover:text-white px-2 py-0.5 rounded-lg bg-slate-800/80 cursor-pointer"
                        >
                          ✕
                        </button>
                      </div>
                    </div>

                    <div className="flex items-center gap-1.5 flex-wrap">
                      {(
                        [
                          { label: "docker ps", cmd: "docker ps -a --format 'table {{.Names}}\\t{{.Status}}'" },
                          { label: "neuroveil сервисы", cmd: "systemctl list-units --type=service --all 'neuroveil-*' --no-pager" },
                          { label: "порты (ss)", cmd: "ss -tulnp | head -n 35" },
                          { label: "диск (df)", cmd: "df -h" },
                          { label: "память (free)", cmd: "free -h" },
                          { label: "uptime", cmd: "uptime && uname -a" },
                          { label: "контейнеры (ls)", cmd: "ls -la /opt/neuroveil/containers" },
                        ] as const
                      ).map((chip) => (
                        <button
                          key={chip.label}
                          type="button"
                          disabled={vpsConsoleBusy}
                          onClick={() => void handleRunVpsConsoleCmd(chip.cmd)}
                          className="px-2 py-0.5 rounded-md bg-slate-800/80 hover:bg-emerald-500/20 border border-slate-700 hover:border-emerald-500/40 text-[10px] font-mono text-slate-300 hover:text-emerald-200 transition cursor-pointer disabled:opacity-40"
                        >
                          {chip.label}
                        </button>
                      ))}
                    </div>

                    <div className="rounded-xl bg-[#050811] border border-slate-800 p-2.5 max-h-60 min-h-[120px] overflow-y-auto font-mono text-[11px] space-y-2 custom-scrollbar select-text">
                      {vpsConsoleEntries.length === 0 ? (
                        <div className="text-slate-500 text-[11px] leading-relaxed">
                          Введите Linux-команду ниже и нажмите Enter (поддерживается переход <code>cd</code>, история команд клавишами ↑/↓ и быстрые кнопки диагностики).
                        </div>
                      ) : (
                        vpsConsoleEntries.map((item) => (
                          <div key={item.id} className="space-y-0.5">
                            <div className="flex items-center justify-between gap-2 text-[10.5px]">
                              <div className="text-emerald-400 break-all">
                                <span className="text-slate-500 mr-1.5">[{item.time}]</span>
                                <span className="text-cyan-400">
                                  {vpsCreds.username || "root"}@{vpsCreds.host}:{item.cwd}#
                                </span>{" "}
                                <span className="text-white font-semibold">{item.command}</span>
                              </div>
                              <span
                                className={`text-[9.5px] px-1.5 py-0.2 rounded shrink-0 ${
                                  item.exitCode === 0 && !item.error
                                    ? "bg-emerald-500/15 text-emerald-300"
                                    : "bg-rose-500/20 text-rose-300"
                                }`}
                              >
                                exit {item.exitCode}
                              </span>
                            </div>
                            {item.error ? (
                              <pre className="whitespace-pre-wrap break-words text-rose-300 text-[10.5px] leading-snug pl-2 border-l-2 border-rose-500/50">
                                {item.error}
                              </pre>
                            ) : item.stdout ? (
                              <pre className="whitespace-pre-wrap break-words text-slate-200 text-[10.5px] leading-snug pl-2 border-l-2 border-slate-700/80">
                                {item.stdout}
                              </pre>
                            ) : (
                              <div className="text-slate-500 text-[10px] pl-2">(вывод пуст)</div>
                            )}
                          </div>
                        ))
                      )}
                      {vpsConsoleBusy && (
                        <div className="text-emerald-400/80 text-[10.5px] flex items-center gap-1.5">
                          <RefreshCw className="w-3 h-3 animate-spin" />
                          <span>Выполнение команды на VPS...</span>
                        </div>
                      )}
                      <div ref={vpsConsoleEndRef} />
                    </div>

                    <div className="flex items-center gap-2">
                      <div className="flex-1 flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-[#050811] border border-slate-700 focus-within:border-emerald-500">
                        <span className="text-[11px] font-mono text-emerald-400 shrink-0 select-none">
                          #
                        </span>
                        <input
                          type="text"
                          value={vpsConsoleInput}
                          onChange={(e) => setVpsConsoleInput(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" && !vpsConsoleBusy) {
                              e.preventDefault();
                              void handleRunVpsConsoleCmd();
                            } else if (e.key === "ArrowUp") {
                              if (vpsConsoleHistory.length > 0) {
                                e.preventDefault();
                                const nextIdx =
                                  vpsConsoleHistoryIdx === -1
                                    ? vpsConsoleHistory.length - 1
                                    : Math.max(0, vpsConsoleHistoryIdx - 1);
                                setVpsConsoleHistoryIdx(nextIdx);
                                setVpsConsoleInput(vpsConsoleHistory[nextIdx] || "");
                              }
                            } else if (e.key === "ArrowDown") {
                              if (vpsConsoleHistoryIdx !== -1) {
                                e.preventDefault();
                                if (vpsConsoleHistoryIdx >= vpsConsoleHistory.length - 1) {
                                  setVpsConsoleHistoryIdx(-1);
                                  setVpsConsoleInput("");
                                } else {
                                  const nextIdx = vpsConsoleHistoryIdx + 1;
                                  setVpsConsoleHistoryIdx(nextIdx);
                                  setVpsConsoleInput(vpsConsoleHistory[nextIdx] || "");
                                }
                              }
                            }
                          }}
                          placeholder="Введите команду (например: docker logs --tail 30 neuroveil-c_...)"
                          disabled={vpsConsoleBusy}
                          className="w-full bg-transparent text-xs font-mono text-white placeholder-slate-500 focus:outline-none select-text"
                        />
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleRunVpsConsoleCmd()}
                        disabled={vpsConsoleBusy || !vpsConsoleInput.trim()}
                        className="px-3.5 py-2 rounded-xl bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 disabled:opacity-45 text-xs font-bold text-white flex items-center gap-1.5 cursor-pointer keep-white shrink-0"
                      >
                        <Play className="w-3.5 h-3.5" />
                        <span>Выполнить</span>
                      </button>
                    </div>
                  </div>
                )}

                {/* Inline SSH Key Manager Panel */}
                {showSshKeysPanel && (
                  <div className="p-3.5 rounded-2xl bg-[#111827] border border-cyan-500/35 space-y-3 shrink-0">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <div className="text-xs font-bold text-cyan-200 flex items-center gap-1.5">
                          <Key className="w-4 h-4 text-cyan-400 shrink-0" />
                          <span>Управление SSH-ключами и защитой входа на VPS</span>
                        </div>
                        <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                          Создайте пару ключей Ed25519, скачайте её и установите на сервер. Перед отключением пароля клиент автоматически проверяет вход по новому ключу, чтобы исключить потерю доступа.
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => setShowSshKeysPanel(false)}
                        className="text-xs text-slate-400 hover:text-white px-2 py-0.5 rounded-lg bg-slate-800/80 cursor-pointer"
                      >
                        ✕
                      </button>
                    </div>

                    {/* Server SSH Auth Policy Bar */}
                    <div className="p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2 text-[11px]">
                        <span
                          className={`px-2 py-0.5 rounded-full border font-semibold ${
                            !vpsSshPasswordAuthEnabled
                              ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                              : "bg-amber-500/15 border-amber-500/35 text-amber-300"
                          }`}
                        >
                          {!vpsSshPasswordAuthEnabled
                            ? "Только SSH-ключи (пароль отключён)"
                            : "Вход по паролю разрешён"}
                        </span>
                        <span className="text-slate-400">
                          Ключей в <code className="text-slate-300">authorized_keys</code>:{" "}
                          <b className="text-slate-200">{vpsSshAuthorizedKeys.length}</b>
                        </span>
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleToggleVpsSshPasswordAuth()}
                        disabled={vpsSshKeysBusy}
                        className={`px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer disabled:opacity-50 ${
                          vpsSshPasswordAuthEnabled
                            ? "bg-rose-500/15 hover:bg-rose-500/25 border-rose-500/40 text-rose-200"
                            : "bg-amber-500/15 hover:bg-amber-500/25 border-amber-500/40 text-amber-200"
                        }`}
                      >
                        <Lock className="w-3.5 h-3.5" />
                        <span>
                          {vpsSshKeysBusy
                            ? "Применение..."
                            : vpsSshPasswordAuthEnabled
                              ? "Отключить вход по паролю"
                              : "Включить вход по паролю обратно"}
                        </span>
                      </button>
                    </div>

                    {/* Server Security Audit & qemu-guest-agent Card */}
                    <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 space-y-2">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-[11px]">
                          <ShieldAlert className={`w-3.5 h-3.5 shrink-0 ${vpsSshSecurityWarnings.length > 0 ? "text-amber-400" : "text-emerald-400"}`} />
                          <span className="font-bold text-slate-200">
                            Аудит безопасности VPS
                          </span>
                          <span
                            className={`px-2 py-0.5 rounded-full border text-[10px] font-semibold ${
                              vpsQemuAgentActive === true
                                ? "bg-rose-500/15 border-rose-500/40 text-rose-300"
                                : vpsQemuAgentActive === false
                                ? "bg-emerald-500/15 border-emerald-500/35 text-emerald-300"
                                : "bg-slate-800 border-slate-700 text-slate-400"
                            }`}
                          >
                            {vpsQemuAgentActive === true
                              ? "qemu-agent: АКТИВЕН"
                              : vpsQemuAgentActive === false
                              ? "qemu-agent: ОТКЛЮЧЁН"
                              : "qemu-agent: не установлен"}
                          </span>
                        </div>
                        {vpsQemuAgentActive !== null && (
                          <button
                            type="button"
                            onClick={() => void handleToggleVpsQemuAgent()}
                            disabled={vpsQemuAgentBusy}
                            className={`px-2.5 py-1 rounded-lg border text-[10.5px] font-semibold cursor-pointer disabled:opacity-50 transition ${
                              vpsQemuAgentActive
                                ? "bg-rose-500/15 hover:bg-rose-500/25 border-rose-500/40 text-rose-200"
                                : "bg-slate-800 hover:bg-slate-700 border-slate-700 text-slate-300"
                            }`}
                          >
                            {vpsQemuAgentBusy
                              ? "Применение..."
                              : vpsQemuAgentActive
                              ? "Заблокировать qemu-agent"
                              : "Включить обратно"}
                          </button>
                        )}
                      </div>

                      {vpsSshSecurityWarnings.length > 0 ? (
                        <div className="space-y-1">
                          {vpsSshSecurityWarnings.map((w, idx) => (
                            <div
                              key={idx}
                              className="px-2.5 py-1.5 rounded-lg bg-amber-950/35 border border-amber-500/35 text-[10.5px] text-amber-200 leading-snug"
                            >
                              • {w}
                            </div>
                          ))}
                        </div>
                      ) : (
                        <div className="text-[10.5px] text-emerald-300">
                          Замечаний не обнаружено: qemu-agent не активен, вход по паролю отключён, подозрительных ключей нет.
                        </div>
                      )}

                      {vpsSshRecentLogins.length > 0 && (
                        <div className="pt-1.5 border-t border-slate-800/80 space-y-1">
                          <div className="text-[10.5px] font-semibold text-slate-400">
                            Последние успешные входы по SSH ({vpsSshRecentLogins.length}):
                          </div>
                          <div className="max-h-32 overflow-y-auto space-y-1 pr-1 custom-scrollbar">
                            {vpsSshRecentLogins.map((entry, idx) => (
                              <div
                                key={`${entry.timestamp}-${entry.ip}-${idx}`}
                                className="px-2 py-1 rounded-lg bg-[#111827] border border-slate-800/80 flex items-center justify-between gap-2 text-[10px] font-mono"
                              >
                                <div className="flex items-center gap-1.5 min-w-0">
                                  <span
                                    className={`px-1.5 py-0.2 rounded shrink-0 ${
                                      entry.method === "publickey"
                                        ? "bg-cyan-500/15 text-cyan-300"
                                        : "bg-amber-500/15 text-amber-300"
                                    }`}
                                  >
                                    {entry.method === "publickey" ? "KEY" : "PWD"}
                                  </span>
                                  <span className="text-slate-200 truncate">{entry.ip || "?"}</span>
                                  {entry.key_fingerprint && (
                                    <span className="text-slate-500 truncate hidden sm:inline">
                                      {entry.key_fingerprint.slice(0, 19)}…
                                    </span>
                                  )}
                                </div>
                                <span className="text-slate-400 shrink-0">
                                  {entry.timestamp.replace("T", " ").slice(0, 16)}
                                </span>
                              </div>
                            ))}
                          </div>
                        </div>
                      )}
                    </div>

                    {/* Step 1: Generate or Load Keypair */}
                    <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 space-y-2.5">
                      <div className="text-[11px] font-bold text-slate-200">
                        1. Создать новый SSH-ключ (Ed25519) или загрузить существующий
                      </div>
                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                        <div>
                          <label className="block text-[10.5px] text-slate-400 mb-1">
                            Комментарий ключа (метка)
                          </label>
                          <input
                            type="text"
                            placeholder="neuroveil-vpn"
                            value={sshKeyComment}
                            onChange={(e) => setSshKeyComment(e.target.value)}
                            className="w-full px-2.5 py-1.5 rounded-xl bg-[#111827] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none select-text"
                          />
                        </div>
                        <div>
                          <label className="block text-[10.5px] text-slate-400 mb-1">
                            Кодовая фраза / Passphrase (опционально)
                          </label>
                          <div className="relative">
                            <input
                              type={showSshPassphrase ? "text" : "password"}
                              placeholder="Оставить пустым — вход без ввода фразы"
                              value={sshKeyGenPassphrase}
                              onChange={(e) => setSshKeyGenPassphrase(e.target.value)}
                              className="w-full pl-2.5 pr-8 py-1.5 rounded-xl bg-[#111827] border border-slate-700 text-xs text-white focus:border-cyan-500 focus:outline-none select-text"
                            />
                            <button
                              type="button"
                              onClick={() => setShowSshPassphrase(!showSshPassphrase)}
                              className="absolute right-2.5 top-2 text-slate-400 hover:text-slate-200 cursor-pointer"
                            >
                              {showSshPassphrase ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                            </button>
                          </div>
                        </div>
                      </div>

                      <div className="flex flex-wrap items-center gap-2">
                        <button
                          type="button"
                          onClick={() => void handleGenerateSshKey({ applyToCreds: false })}
                          disabled={vpsSshKeysBusy}
                          className="px-3 py-1.5 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-50 text-xs font-bold text-white flex items-center gap-1.5 cursor-pointer keep-white"
                        >
                          <Key className="w-3.5 h-3.5" />
                          <span>Создать ключ Ed25519</span>
                        </button>
                        <label className="px-3 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer">
                          <Upload className="w-3.5 h-3.5" />
                          <span>Загрузить из файла</span>
                          <input
                            type="file"
                            className="hidden"
                            onChange={(e) => {
                              const f = e.target.files?.[0] || null;
                              e.target.value = "";
                              void handleImportSshKeyFile(f, { applyToCreds: false });
                            }}
                          />
                        </label>
                      </div>

                      {generatedSshKey && (
                        <div className="p-2.5 rounded-xl bg-emerald-950/20 border border-emerald-500/35 space-y-2">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="text-[11px] text-emerald-300 font-semibold flex items-center gap-1.5">
                              <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                              <span>
                                Ключ {generatedSshKey.key_type}
                                {generatedSshKey.encrypted ? " (с passphrase)" : ""}
                              </span>
                            </div>
                            {generatedSshKey.fingerprint && (
                              <span className="text-[10px] font-mono text-slate-300 truncate max-w-full">
                                {generatedSshKey.fingerprint}
                              </span>
                            )}
                          </div>

                          <div className="flex flex-wrap items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() =>
                                downloadTextFile("id_ed25519", generatedSshKey.private_key)
                              }
                              className="px-2.5 py-1.5 rounded-lg bg-emerald-500/20 hover:bg-emerald-500/30 border border-emerald-500/40 text-[11px] font-bold text-emerald-200 flex items-center gap-1.5 cursor-pointer"
                            >
                              <Download className="w-3.5 h-3.5" />
                              <span>Скачать приватный (id_ed25519)</span>
                            </button>
                            {generatedSshKey.public_key && (
                              <>
                                <button
                                  type="button"
                                  onClick={() =>
                                    downloadTextFile("id_ed25519.pub", `${generatedSshKey.public_key}\n`)
                                  }
                                  className="px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer"
                                >
                                  <Download className="w-3.5 h-3.5" />
                                  <span>Скачать публичный (.pub)</span>
                                </button>
                                <button
                                  type="button"
                                  onClick={() => {
                                    void navigator.clipboard
                                      .writeText(generatedSshKey.public_key)
                                      .catch(() => {});
                                    showNotice("info", "Публичный SSH-ключ скопирован в буфер");
                                  }}
                                  className="px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer"
                                >
                                  <Copy className="w-3 h-3" />
                                  <span>Копировать .pub</span>
                                </button>
                              </>
                            )}
                          </div>

                          <label className="flex items-start gap-2 cursor-pointer pt-0.5">
                            <input
                              type="checkbox"
                              className="mt-0.5"
                              checked={sshDisablePassOnInstall}
                              onChange={(e) => setSshDisablePassOnInstall(e.target.checked)}
                            />
                            <span className="text-[11px] text-slate-200 leading-snug">
                              <b className="text-rose-300">Отключить вход по паролю после контрольной проверки ключа</b> — сначала скачайте приватный файл <code className="text-[10px] text-slate-300">id_ed25519</code> и сохраните его в надёжном месте!
                            </span>
                          </label>

                          <button
                            type="button"
                            onClick={() => void handleInstallSshKeyToVps("generated")}
                            disabled={vpsSshKeysBusy}
                            className="w-full py-2 px-3 rounded-xl bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 disabled:opacity-50 text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white"
                          >
                            <ShieldCheck className="w-4 h-4" />
                            <span>
                              {vpsSshKeysBusy
                                ? "Установка и проверка ключа..."
                                : sshDisablePassOnInstall
                                  ? "Установить ключ, проверить вход и отключить пароль"
                                  : "Установить ключ на VPS и проверить вход"}
                            </span>
                          </button>
                        </div>
                      )}
                    </div>

                    {/* Step 2: Add Existing Public Key Manually */}
                    <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 space-y-2">
                      <div className="text-[11px] font-bold text-slate-200">
                        2. Добавить готовый публичный ключ (.pub) вручную
                      </div>
                      <div className="flex flex-col sm:flex-row gap-2">
                        <input
                          type="text"
                          placeholder="ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA... my-pc"
                          value={customSshPubKeyInput}
                          onChange={(e) => setCustomSshPubKeyInput(e.target.value)}
                          className="flex-1 px-2.5 py-1.5 rounded-xl bg-[#111827] border border-slate-700 text-[11px] text-white font-mono focus:border-cyan-500 focus:outline-none select-text"
                        />
                        <button
                          type="button"
                          onClick={() => void handleInstallSshKeyToVps("custom_pub")}
                          disabled={vpsSshKeysBusy || !customSshPubKeyInput.trim()}
                          className="px-3 py-1.5 rounded-xl bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-500/40 disabled:opacity-50 text-xs font-semibold text-cyan-200 whitespace-nowrap cursor-pointer"
                        >
                          Добавить на VPS
                        </button>
                      </div>
                    </div>

                    {/* Step 3: Installed Authorized Keys List */}
                    <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 space-y-2">
                      <div className="text-[11px] font-bold text-slate-200">
                        3. Установленные ключи на сервере (~/.ssh/authorized_keys)
                      </div>
                      {vpsSshAuthorizedKeys.length === 0 ? (
                        <div className="text-[11px] text-slate-400">
                          На этом VPS пока не добавлено ни одного SSH-ключа.
                        </div>
                      ) : (
                        <div className="space-y-1.5 max-h-44 overflow-y-auto pr-1">
                          {vpsSshAuthorizedKeys.map((k, idx) => {
                            const isLastLocked =
                              !vpsSshPasswordAuthEnabled && vpsSshAuthorizedKeys.length <= 1;
                            return (
                              <div
                                key={`${k.preview}-${idx}`}
                                className="px-2.5 py-2 rounded-xl bg-[#111827] border border-slate-800 flex items-center justify-between gap-2"
                              >
                                <div className="min-w-0 flex-1">
                                  <div className="flex items-center gap-1.5 flex-wrap">
                                    <span className="px-1.5 py-0.5 rounded bg-cyan-500/15 border border-cyan-500/30 text-[10px] font-mono text-cyan-300">
                                      {k.key_type}
                                    </span>
                                    <span className="text-[11px] font-semibold text-slate-200 truncate">
                                      {k.comment || "Без комментария"}
                                    </span>
                                  </div>
                                  <div className="text-[10px] font-mono text-slate-400 truncate mt-0.5">
                                    {k.preview}
                                  </div>
                                </div>
                                <button
                                  type="button"
                                  onClick={() => void handleRemoveVpsSshKey(k.public_key)}
                                  disabled={vpsSshKeysBusy || isLastLocked}
                                  title={
                                    isLastLocked
                                      ? "Нельзя удалить последний ключ, пока отключён вход по паролю"
                                      : "Удалить этот ключ с VPS"
                                  }
                                  className="p-1.5 rounded-lg bg-rose-950/40 hover:bg-rose-900/50 border border-rose-500/30 text-rose-300 disabled:opacity-35 cursor-pointer shrink-0"
                                >
                                  <Trash2 className="w-3.5 h-3.5" />
                                </button>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  </div>
                )}

                {/* Inline Bulk VPS IP Replacement Panel */}
                {showReplaceIpPanel && (() => {
                  const uniqueServers = Array.from(
                    new Set(profiles.map((p) => (p.server || "").trim()).filter(Boolean))
                  );
                  const quickNewTargets = Array.from(
                    new Set(
                      [vpsDetectedIpv4, vpsDetectedIpv6, vpsCreds.host.trim()]
                        .filter((x): x is string => Boolean(x && x.trim()))
                    )
                  );
                  return (
                    <div className="p-3.5 rounded-2xl bg-indigo-950/25 border border-indigo-500/40 space-y-2.5 shrink-0">
                      <div className="flex items-start justify-between gap-2">
                        <div>
                          <div className="text-xs font-bold text-indigo-200">
                            Массовая замена IP-адреса VPS на всех созданных конфигах
                          </div>
                          <div className="text-[11px] text-slate-400 mt-0.5">
                            Контейнеры и протоколы на VPS слушают <code>::</code> и не привязаны к старому IP. Укажите старый и новый адрес (IPv4, IPv6 или домен) — все профили и URI-ссылки обновятся мгновенно.
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => setShowReplaceIpPanel(false)}
                          className="text-xs text-slate-400 hover:text-white px-2 py-0.5 rounded-lg bg-slate-800/80 cursor-pointer"
                        >
                          ✕
                        </button>
                      </div>

                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                        <div className="space-y-1">
                          <label className="block text-[10.5px] text-slate-400">
                            Старый IP / хост (в конфигах)
                          </label>
                          <input
                            type="text"
                            placeholder="Например: 185.22.14.99"
                            value={replaceOldIp}
                            onChange={(e) => setReplaceOldIp(e.target.value)}
                            className="w-full px-2.5 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-indigo-500 focus:outline-none select-text"
                          />
                          {uniqueServers.length > 0 && (
                            <div className="flex flex-wrap gap-1 pt-0.5">
                              {uniqueServers.slice(0, 6).map((srv) => (
                                <button
                                  key={srv}
                                  type="button"
                                  onClick={() => setReplaceOldIp(srv)}
                                  className="px-1.5 py-0.5 rounded bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[10px] font-mono text-slate-300 cursor-pointer"
                                  title="Выбрать как старый IP"
                                >
                                  {srv}
                                </button>
                              ))}
                            </div>
                          )}
                        </div>

                        <div className="space-y-1">
                          <label className="block text-[10.5px] text-slate-400">
                            Новый IP / хост (IPv4, IPv6 или домен)
                          </label>
                          <input
                            type="text"
                            placeholder="Например: 45.10.20.30 или 2a01:4f8:..."
                            value={replaceNewIp}
                            onChange={(e) => setReplaceNewIp(e.target.value)}
                            className="w-full px-2.5 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none select-text"
                          />
                          {quickNewTargets.length > 0 && (
                            <div className="flex flex-wrap gap-1 pt-0.5">
                              {quickNewTargets.map((srv) => (
                                <button
                                  key={srv}
                                  type="button"
                                  onClick={() => setReplaceNewIp(srv)}
                                  className="px-1.5 py-0.5 rounded bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/35 text-[10px] font-mono text-cyan-300 cursor-pointer"
                                  title="Выбрать как новый IP"
                                >
                                  {srv}
                                </button>
                              ))}
                            </div>
                          )}
                        </div>
                      </div>

                      <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
                        <button
                          type="button"
                          onClick={() => void handleReplaceVpsIp()}
                          disabled={replaceIpBusy || !replaceOldIp.trim() || !replaceNewIp.trim()}
                          className="px-4 py-1.5 rounded-xl bg-gradient-to-r from-indigo-600 to-cyan-600 hover:from-indigo-500 hover:to-cyan-500 disabled:opacity-50 text-xs font-bold text-white flex items-center gap-1.5 cursor-pointer keep-white"
                        >
                          <RefreshCw className={`w-3.5 h-3.5 ${replaceIpBusy ? "animate-spin" : ""}`} />
                          <span>
                            {replaceIpBusy ? "Замена IP..." : "Заменить IP на всех конфигах"}
                          </span>
                        </button>
                        {replaceIpResult && (
                          <span className="text-[11px] font-semibold text-emerald-300 flex items-center gap-1">
                            <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                            <span>{replaceIpResult.message}</span>
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })()}

                {/* Container-Centric Workspace */}
                <div className="flex-1 overflow-y-auto overflow-x-hidden space-y-2.5 pr-1 custom-scrollbar min-h-0 min-w-0">
                  {/* VIEW 1: CONTAINERS LIST */}
                  {vpsAdminView === "containers" && (
                    <>
                      {vpsContainers.length === 0 ? (
                        <div className="p-6 rounded-2xl bg-[#111827] border text-center space-y-3">
                          <Box className="w-8 h-8 text-slate-500 mx-auto" />
                          <div>
                            <div className="text-xs font-bold text-white">На сервере пока нет контейнеров VPN</div>
                            <p className="text-[11px] text-slate-400 mt-1">
                              Нажмите «+ Новый контейнер» вверху панели — каждый деплой создаёт изолированный контейнер со свободными портами и выбранными протоколами.
                            </p>
                          </div>
                        </div>
                      ) : (
                        <>
                          <div className="flex flex-wrap items-center justify-between gap-2 px-1 min-w-0">
                            <span className="text-[11px] font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
                              <Box className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                              <span>Контейнеры ({vpsContainers.length})</span>
                            </span>
                            <span className="text-[10.5px] text-slate-500">
                              Выберите контейнер для просмотра ключей и живой активности
                            </span>
                          </div>
                          <div className="p-2.5 rounded-2xl nv-vps-card space-y-2 min-w-0">
                          {vpsContainers.map((c) => {
                            const isBusy = containerBusyId === c.id;
                            const isRunning = c.status === "running";
                            const confirmingDelete = confirmDeleteContainerId === c.id;
                            const containerProfiles = syncedServerProfiles.filter(
                              (p) => p.container_id === c.id
                            );
                            const containerEntryCount = buildVpsConfigEntries(containerProfiles).length;
                            const activeCount = containerProfiles.filter(
                              (p) => getVpsKeyActivity(p).isActive
                            ).length;
                            const flowingCount = containerProfiles.filter(
                              (p) => getVpsKeyActivity(p).dataFlowing
                            ).length;
                            return (
                              <div
                                key={c.id}
                                className={`p-3 rounded-xl nv-key-row space-y-2.5 min-w-0 ${
                                  flowingCount > 0 ? "is-live" : activeCount > 0 ? "is-online" : ""
                                }`}
                              >
                                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5 min-w-0">
                                  <div className="min-w-0 flex-1 space-y-1">
                                    <div className="flex items-center gap-2 flex-wrap min-w-0">
                                      <span
                                        className={`w-2 h-2 rounded-full shrink-0 ${
                                          isRunning
                                            ? "bg-emerald-400 shadow-[0_0_7px_rgba(52,211,153,0.85)]"
                                            : "bg-slate-500"
                                        }`}
                                        title={isRunning ? "Контейнер запущен" : "Контейнер остановлен"}
                                      />
                                      <span className="text-[13px] font-bold text-white truncate">
                                        {c.name}
                                      </span>
                                      <span className="text-[10px] font-mono px-1.5 py-0.5 rounded-md nv-vps-chip shrink-0">
                                        {c.id}
                                      </span>
                                      <span className="text-[10px] font-mono px-1.5 py-0.5 rounded-md bg-indigo-500/14 text-indigo-300 uppercase shrink-0">
                                        {c.runtime}
                                      </span>
                                      <span
                                        className={`text-[10px] px-2 py-0.5 rounded-full font-semibold shrink-0 ${
                                          isRunning
                                            ? "bg-emerald-500/14 text-emerald-300"
                                            : "nv-vps-chip text-slate-400"
                                        }`}
                                      >
                                        {isRunning ? "Запущен" : "Остановлен"}
                                      </span>
                                      {activeCount > 0 && (
                                        <span
                                          className="inline-flex items-center gap-1.5 text-[10px] px-2 py-0.5 rounded-full bg-emerald-500/18 text-emerald-300 font-semibold shrink-0"
                                          title={
                                            flowingCount > 0
                                              ? `Через ${flowingCount} ключ(ей) прямо сейчас идёт трафик`
                                              : `Активных ключей: ${activeCount}`
                                          }
                                        >
                                          <span className="relative flex h-1.5 w-1.5 shrink-0 items-center justify-center">
                                            {flowingCount > 0 && (
                                              <span className="animate-ping absolute inline-flex h-2.5 w-2.5 rounded-full bg-emerald-400 opacity-75" />
                                            )}
                                            <span className="relative inline-flex rounded-full h-1.5 w-1.5 bg-emerald-400" />
                                          </span>
                                          <span>
                                            {flowingCount > 0
                                              ? `Трафик (${flowingCount})`
                                              : `Онлайн (${activeCount})`}
                                          </span>
                                        </span>
                                      )}
                                    </div>
                                    <div className="text-[11px] text-slate-400 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 pl-4">
                                      <span>
                                        Ключей: <b className="text-slate-200">{c.client_count}</b>
                                      </span>
                                      {c.ports.length > 0 && (
                                        <span className="font-mono break-all">
                                          • Порты: <b className="text-cyan-300">{c.ports.join(", ")}</b>
                                        </span>
                                      )}
                                      {c.created_at && <span>• Создан: {c.created_at}</span>}
                                    </div>
                                  </div>

                                  <div className="flex items-center gap-1 shrink-0 flex-wrap sm:flex-nowrap">
                                    <button
                                      type="button"
                                      onClick={() => {
                                        setSelectedAdminContainerId(c.id);
                                        setVpsAdminView("container_keys");
                                      }}
                                      className="h-7 px-2.5 rounded-lg bg-indigo-500/18 hover:bg-indigo-500/28 text-[11px] font-bold text-indigo-200 flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap"
                                      title="Просмотреть все ключи и конфигурации в этом контейнере"
                                    >
                                      <Key className="w-3 h-3 shrink-0" />
                                      <span>Ключи ({containerEntryCount})</span>
                                    </button>

                                    <button
                                      type="button"
                                      onClick={() => {
                                        setSelectedAdminContainerId(c.id);
                                        selectContainerAvailableProtocols(c.id);
                                        setVpsAdminView("new_key");
                                      }}
                                      className="h-7 px-2.5 rounded-lg bg-cyan-500/14 hover:bg-cyan-500/24 text-[11px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                      title="Выпустить ключи в этом контейнере"
                                    >
                                      <UserPlus className="w-3 h-3 shrink-0" />
                                      <span>+ Ключ</span>
                                    </button>

                                    <button
                                      type="button"
                                      disabled={isBusy}
                                      onClick={() =>
                                        void handleManageContainer(c.id, isRunning ? "stop" : "start")
                                      }
                                      className={`h-7 px-2.5 rounded-lg text-[11px] font-semibold flex items-center gap-1 transition cursor-pointer disabled:opacity-50 whitespace-nowrap ${
                                        isRunning
                                          ? "bg-amber-500/14 hover:bg-amber-500/24 text-amber-300"
                                          : "bg-emerald-500/14 hover:bg-emerald-500/24 text-emerald-300"
                                      }`}
                                    >
                                      {isRunning ? (
                                        <>
                                          <Square className="w-3 h-3 shrink-0" />
                                          <span>Стоп</span>
                                        </>
                                      ) : (
                                        <>
                                          <Play className="w-3 h-3 shrink-0" />
                                          <span>Старт</span>
                                        </>
                                      )}
                                    </button>

                                    <button
                                      type="button"
                                      disabled={isBusy}
                                      onClick={() => void handleManageContainer(c.id, "restart")}
                                      className="h-7 px-2.5 rounded-lg nv-tonal-btn text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer disabled:opacity-50 whitespace-nowrap"
                                      title="Перезапустить контейнер"
                                    >
                                      <RotateCcw className={`w-3 h-3 shrink-0 ${isBusy ? "animate-spin" : ""}`} />
                                      <span>Рестарт</span>
                                    </button>

                                    {confirmingDelete ? (
                                      <div className="flex items-center gap-1">
                                        <button
                                          type="button"
                                          disabled={isBusy}
                                          onClick={() => void handleManageContainer(c.id, "delete")}
                                          className="h-7 px-2.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-[11px] font-bold text-white cursor-pointer disabled:opacity-50 keep-white whitespace-nowrap"
                                        >
                                          Удалить?
                                        </button>
                                        <button
                                          type="button"
                                          disabled={isBusy}
                                          onClick={() => setConfirmDeleteContainerId(null)}
                                          className="h-7 px-2 rounded-lg nv-tonal-btn text-[11px] text-slate-300 cursor-pointer whitespace-nowrap"
                                        >
                                          Отмена
                                        </button>
                                      </div>
                                    ) : (
                                      <button
                                        type="button"
                                        disabled={isBusy}
                                        onClick={() => setConfirmDeleteContainerId(c.id)}
                                        className="w-7 h-7 rounded-lg bg-rose-500/12 hover:bg-rose-500/24 text-rose-300 flex items-center justify-center transition cursor-pointer disabled:opacity-50 shrink-0"
                                        title="Удалить контейнер с VPS и убрать связанные профили"
                                      >
                                        <Trash2 className="w-3.5 h-3.5" />
                                      </button>
                                    )}
                                  </div>
                                </div>

                                {c.protocols.length > 0 && (
                                  <div className="flex flex-wrap gap-1.5 pl-4">
                                    {c.protocols.map((proto, idx) => (
                                      <span
                                        key={idx}
                                        className="px-2 py-0.5 rounded-md nv-vps-chip text-[10px] font-mono"
                                      >
                                        {proto}
                                      </span>
                                    ))}
                                  </div>
                                )}
                              </div>
                            );
                          })}
                          </div>
                        </>
                      )}
                    </>
                  )}

                  {/* VIEW 2: SELECTED CONTAINER KEYS — Modern Aligned Rows + Live Activity */}
                  {vpsAdminView === "container_keys" && (() => {
                    const activeContainer =
                      vpsContainers.find((c) => c.id === selectedAdminContainerId) ||
                      vpsContainers[0];
                    const activeCid = activeContainer?.id || selectedAdminContainerId;
                    const filteredRaw = syncedServerProfiles.filter(
                      (p) => !activeCid || p.container_id === activeCid
                    );
                    const filteredEntries = buildVpsConfigEntries(filteredRaw);
                    const containerActiveKeys = filteredRaw.filter(
                      (p) => getVpsKeyActivity(p).isActive
                    ).length;
                    const containerFlowingKeys = filteredRaw.filter(
                      (p) => getVpsKeyActivity(p).dataFlowing
                    ).length;

                    return (
                      <div className="space-y-2.5">
                        {/* Container Header Strip */}
                        <div className="p-3 rounded-2xl nv-vps-card flex flex-wrap items-center justify-between gap-2.5">
                          <div className="flex items-center gap-2.5 min-w-0 flex-1">
                            <button
                              type="button"
                              onClick={() => setVpsAdminView("containers")}
                              className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer shrink-0"
                            >
                              <ChevronLeft className="w-3.5 h-3.5" />
                              <span>Контейнеры</span>
                            </button>
                            <div className="min-w-0 flex-1">
                              <div className="text-[13px] font-bold text-white flex items-center gap-2 flex-wrap min-w-0">
                                <span className="truncate">
                                  {activeContainer?.name || "Ключи контейнера"}
                                </span>
                                {activeContainer && (
                                  <span className="text-[10px] font-mono px-1.5 py-0.5 rounded-md nv-vps-chip shrink-0">
                                    {activeContainer.id}
                                  </span>
                                )}
                                {containerActiveKeys > 0 && (
                                  <span
                                    className="inline-flex items-center gap-1.5 text-[10px] px-2 py-0.5 rounded-full bg-emerald-500/16 text-emerald-300 font-semibold shrink-0"
                                    title={
                                      containerFlowingKeys > 0
                                        ? `Через ${containerFlowingKeys} ключ(ей) прямо сейчас идут данные`
                                        : `Онлайн ключей: ${containerActiveKeys}`
                                    }
                                  >
                                    <span className="relative flex h-1.5 w-1.5 shrink-0 items-center justify-center">
                                      {containerFlowingKeys > 0 && (
                                        <span className="animate-ping absolute inline-flex h-2.5 w-2.5 rounded-full bg-emerald-400 opacity-75" />
                                      )}
                                      <span className="relative inline-flex rounded-full h-1.5 w-1.5 bg-emerald-400" />
                                    </span>
                                    Онлайн: {containerActiveKeys}
                                  </span>
                                )}
                              </div>
                              <div className="text-[11px] text-slate-400 flex flex-wrap items-center gap-x-2 mt-0.5">
                                <span>
                                  Ключей: <b className="text-slate-200">{filteredEntries.length}</b>
                                </span>
                                {activeContainer && activeContainer.ports.length > 0 && (
                                  <span className="font-mono text-slate-400">
                                    • Порты: <span className="text-cyan-300">{activeContainer.ports.join(", ")}</span>
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>

                          <div className="flex items-center gap-1.5 shrink-0">
                            <button
                              type="button"
                              onClick={() => setVpsLiveMonitor((v) => !v)}
                              className={`h-8 px-2.5 rounded-xl text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer whitespace-nowrap ${
                                vpsLiveMonitor
                                  ? "bg-emerald-500/18 text-emerald-300"
                                  : "nv-tonal-btn text-slate-300"
                              }`}
                              title={
                                vpsLiveMonitor
                                  ? "Live-мониторинг включён (1 общая SSH-сессия, обновление каждые 12с без нагрузки на сервер и с паузой в фоне)"
                                  : "Включить щадящий Live-мониторинг активности и трафика (1 общая SSH-сессия, раз в 12с)"
                              }
                            >
                              <span className="relative flex h-2 w-2 shrink-0 items-center justify-center">
                                {vpsLiveMonitor && (
                                  <span
                                    className={`animate-ping absolute inline-flex h-full w-full rounded-full bg-emerald-400 ${
                                      vpsLiveTicking ? "opacity-90" : "opacity-55"
                                    }`}
                                  />
                                )}
                                <span
                                  className={`relative inline-flex rounded-full h-1.5 w-1.5 ${
                                    vpsLiveMonitor ? "bg-emerald-400" : "bg-slate-400"
                                  }`}
                                />
                              </span>
                              <span>Live</span>
                            </button>

                            {activeContainer && (
                              <button
                                type="button"
                                onClick={() => {
                                  setSelectedAdminContainerId(activeContainer.id);
                                  selectContainerAvailableProtocols(activeContainer.id);
                                  setVpsAdminView("new_key");
                                }}
                                className="h-8 px-3 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 text-[11px] font-bold text-white flex items-center gap-1.5 cursor-pointer keep-white shrink-0 whitespace-nowrap"
                              >
                                <UserPlus className="w-3.5 h-3.5" />
                                <span>+ Ключ</span>
                              </button>
                            )}
                          </div>
                        </div>

                        {filteredEntries.length === 0 ? (
                          <div className="p-6 rounded-2xl nv-vps-card text-center space-y-3">
                            <div className="text-xs text-slate-400">
                              В этом контейнере пока нет ключей.
                            </div>
                            {activeContainer && (
                              <button
                                type="button"
                                onClick={() => {
                                  setSelectedAdminContainerId(activeContainer.id);
                                  selectContainerAvailableProtocols(activeContainer.id);
                                  setVpsAdminView("new_key");
                                }}
                                className="px-4 py-2 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 text-xs font-bold text-white cursor-pointer keep-white"
                              >
                                + Создать первый ключ
                              </button>
                            )}
                          </div>
                        ) : (
                          <div className="p-2.5 rounded-2xl nv-vps-card space-y-1.5">
                          {filteredEntries.map((entry) => {
                            if (entry.kind === "multi") {
                              const isExpanded = expandedMultiGroupIds.includes(entry.keyId);
                              const allPinnedOnPc = entry.profiles.every((sub) =>
                                isServerProfilePinnedOnPc(sub)
                              );
                              const totalUp = entry.profiles.reduce(
                                (sum, sub) => sum + (sub.total_up_bytes || 0),
                                0
                              );
                              const totalDown = entry.profiles.reduce(
                                (sum, sub) => sum + (sub.total_down_bytes || 0),
                                0
                              );
                              const uniquePorts = Array.from(
                                new Set(entry.profiles.map((sub) => sub.port))
                              );
                              const isDeleting = deletingMultiGroupId === entry.keyId;
                              const groupActs = entry.profiles.map((sub) => getVpsKeyActivity(sub));
                              const groupFlowing = groupActs.some((a) => a.dataFlowing);
                              const groupActive = groupActs.some((a) => a.isActive);
                              const groupMaxBps = groupActs.reduce((m, a) => Math.max(m, a.bps), 0);

                              return (
                                <div
                                  key={entry.keyId}
                                  className={`p-3 rounded-xl nv-key-row space-y-2.5 ${
                                    groupFlowing ? "is-live" : groupActive ? "is-online" : ""
                                  }`}
                                >
                                  <div className="flex flex-col md:flex-row md:items-center justify-between gap-2.5">
                                    <div className="min-w-0 flex-1 space-y-1.5">
                                      <div className="flex items-center gap-2 min-w-0 flex-wrap">
                                        <span className="text-[10px] px-2 py-0.5 rounded-md bg-indigo-500/20 text-indigo-300 font-bold inline-flex items-center gap-1 shrink-0">
                                          <Layers className="w-3 h-3" />
                                          <span>МУЛЬТИ ×{entry.profiles.length}</span>
                                        </span>
                                        <span className="text-[12.5px] font-bold text-white truncate min-w-0">
                                          {entry.groupName}
                                        </span>
                                        {groupActive && (
                                          <span
                                            className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full bg-emerald-500/18 text-emerald-300 text-[10px] font-semibold shrink-0 whitespace-nowrap"
                                            title={
                                              groupFlowing
                                                ? groupMaxBps >= 512
                                                  ? `Через мульти-ключ идут данные (${formatBytes(groupMaxBps)}/с)`
                                                  : "Через мульти-ключ прямо сейчас идёт трафик"
                                                : "Один или несколько протоколов в группе активны"
                                            }
                                          >
                                            <span className="relative flex h-2 w-2 shrink-0 items-center justify-center">
                                              {groupFlowing && (
                                                <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-emerald-400 opacity-75" />
                                              )}
                                              <span className="relative inline-flex rounded-full h-1.5 w-1.5 bg-emerald-400" />
                                            </span>
                                            <span>
                                              {groupFlowing
                                                ? groupMaxBps >= 512
                                                  ? `${formatBytes(groupMaxBps)}/с`
                                                  : "Данные идут"
                                                : "Онлайн"}
                                            </span>
                                          </span>
                                        )}
                                        {allPinnedOnPc && (
                                          <span className="text-[10px] px-1.5 py-0.5 rounded-md bg-emerald-500/12 text-emerald-300 font-semibold shrink-0 whitespace-nowrap">
                                            {isMobilePlatform ? "В списке" : "На ПК"}
                                          </span>
                                        )}
                                      </div>

                                      <div className="flex items-center gap-1.5 flex-wrap">
                                        {entry.profiles.map((sub) => (
                                          <span key={sub.id}>
                                            {renderProtocolBadge(sub.protocol, sub.awg_version)}
                                          </span>
                                        ))}
                                      </div>

                                      <div className="text-[10.5px] text-slate-400 font-mono flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                                        <span>{entry.profiles[0]?.server}</span>
                                        <span>• Порты: {uniquePorts.join(", ")}</span>
                                        {(() => {
                                          const grpDate =
                                            entry.profiles.find((sub) => sub.created_at)?.created_at ||
                                            vpsMultiGroups.find((g) => g.id === entry.keyId)?.created_at ||
                                            activeContainer?.created_at;
                                          return grpDate ? (
                                            <span className="text-slate-300">• Создан: {grpDate}</span>
                                          ) : null;
                                        })()}
                                        <span className={groupFlowing ? "text-emerald-300" : ""}>
                                          • ↑ {formatBytes(totalUp)} / ↓ {formatBytes(totalDown)}
                                        </span>
                                      </div>
                                    </div>

                                    <div className="flex items-center gap-1 shrink-0 flex-wrap sm:flex-nowrap">
                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleCopyMultiUris(
                                            entry.profiles,
                                            entry.groupName,
                                            entry.keyId
                                          )
                                        }
                                        className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                        title="Скопировать все URI мульти-протокола"
                                      >
                                        {copiedMultiId === entry.keyId ? (
                                          <Check className="w-3 h-3 text-emerald-400" />
                                        ) : (
                                          <Copy className="w-3 h-3" />
                                        )}
                                        <span>URI</span>
                                      </button>

                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleExportMultiJson(
                                            entry.profiles,
                                            entry.groupName
                                          )
                                        }
                                        className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-slate-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                        title="Скачать единый мульти-протокол (.json для sing-box / NeuroVeil)"
                                      >
                                        <FileCode className="w-3 h-3" />
                                        <span>.json</span>
                                      </button>

                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleExportMultiZip(
                                            entry.profiles,
                                            entry.groupName
                                          )
                                        }
                                        className="h-7 px-2 rounded-lg bg-emerald-500/14 hover:bg-emerald-500/24 text-[10.5px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                        title="Скачать полный пакет мульти-протокола (.zip: .conf + .json + URI)"
                                      >
                                        <Archive className="w-3 h-3" />
                                        <span>.zip</span>
                                      </button>

                                      {!allPinnedOnPc && (
                                        <button
                                          type="button"
                                          onClick={() =>
                                            void handlePinMultiGroupOnPc(
                                              entry.profiles,
                                              entry.groupName
                                            )
                                          }
                                          className="h-7 px-2 rounded-lg bg-cyan-500/14 hover:bg-cyan-500/24 text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                          title={isMobilePlatform ? "Добавить все ключи мульти-протокола в список" : "Добавить все ключи мульти-протокола на этот ПК"}
                                        >
                                          <Monitor className="w-3 h-3" />
                                          <span>{isMobilePlatform ? "Добавить" : "На ПК"}</span>
                                        </button>
                                      )}

                                      <button
                                        type="button"
                                        onClick={() =>
                                          setExpandedMultiGroupIds((prev) =>
                                            prev.includes(entry.keyId)
                                              ? prev.filter((id) => id !== entry.keyId)
                                              : [...prev, entry.keyId]
                                          )
                                        }
                                        className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                        title="Показать или скрыть отдельные протоколы в составе мульти-ключа"
                                      >
                                        {isExpanded ? (
                                          <ChevronUp className="w-3 h-3" />
                                        ) : (
                                          <ChevronDown className="w-3 h-3" />
                                        )}
                                        <span>({entry.profiles.length})</span>
                                      </button>

                                      <button
                                        type="button"
                                        disabled={isDeleting}
                                        onClick={() =>
                                          void handleDeleteMultiGroup(
                                            entry.groupId,
                                            entry.groupName,
                                            entry.profiles,
                                            entry.keyId
                                          )
                                        }
                                        className="w-7 h-7 rounded-lg bg-rose-500/12 hover:bg-rose-500/24 text-rose-300 flex items-center justify-center transition cursor-pointer disabled:opacity-50 shrink-0"
                                        title="Удалить весь мульти-протокол с VPS"
                                      >
                                        <Trash2 className="w-3.5 h-3.5" />
                                      </button>
                                    </div>
                                  </div>

                                  {isExpanded && (
                                    <div className="pt-2 border-t border-white/5 space-y-1.5">
                                      {entry.profiles.map((sub) => {
                                        const subAwgConfSupported =
                                          sub.protocol === "amneziawg" ||
                                          sub.protocol === "awg2" ||
                                          sub.protocol === "awg_quic" ||
                                          sub.protocol === "awg_vless" ||
                                          sub.protocol === "wireguard";
                                        const subPinnedOnPc = isServerProfilePinnedOnPc(sub);
                                        const subAct = getVpsKeyActivity(sub);

                                        return (
                                          <div
                                            key={getVpsProfileStableKey(sub)}
                                            className={`px-2.5 py-2 rounded-lg nv-stats-strip flex flex-col sm:flex-row sm:items-center justify-between gap-2 ${
                                              subAct.dataFlowing
                                                ? "ring-1 ring-emerald-400/35"
                                                : subAct.isActive
                                                  ? "ring-1 ring-emerald-500/20"
                                                  : ""
                                            }`}
                                          >
                                            <div className="min-w-0 flex-1 space-y-0.5">
                                              <div className="flex items-center gap-2 min-w-0 flex-wrap">
                                                {renderProtocolBadge(sub.protocol, sub.awg_version)}
                                                <span className="text-[11.5px] font-bold text-white truncate min-w-0">
                                                  {sub.name}
                                                </span>
                                                {renderVpsKeyLiveBadge(sub)}
                                                {subPinnedOnPc && (
                                                  <span className="text-[10px] px-1.5 py-0.2 rounded-md bg-emerald-500/12 text-emerald-300 font-semibold shrink-0 whitespace-nowrap">
                                                    {isMobilePlatform ? "В списке" : "На ПК"}
                                                  </span>
                                                )}
                                              </div>
                                              <div className="text-[10.5px] text-slate-400 font-mono flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                                                <span>
                                                  {formatHostPort(sub.server, sub.port)}
                                                </span>
                                                {sub.awg_local_address && (
                                                  <span>• {sub.awg_local_address}</span>
                                                )}
                                                {(sub.created_at || activeContainer?.created_at) && (
                                                  <span className="text-slate-300">
                                                    • Создан: {sub.created_at || activeContainer?.created_at}
                                                  </span>
                                                )}
                                                <span className={subAct.dataFlowing ? "text-emerald-300" : ""}>
                                                  • ↑ {formatBytes(sub.total_up_bytes || 0)} / ↓{" "}
                                                  {formatBytes(sub.total_down_bytes || 0)}
                                                </span>
                                              </div>
                                            </div>

                                            <div className="flex items-center gap-1 shrink-0 flex-nowrap">
                                              <button
                                                type="button"
                                                onClick={() => handleCopyUri(sub)}
                                                className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                                title="Скопировать ссылку-ключ"
                                              >
                                                {copiedId === sub.id ? (
                                                  <Check className="w-3 h-3 text-emerald-400" />
                                                ) : (
                                                  <Copy className="w-3 h-3" />
                                                )}
                                                <span>URI</span>
                                              </button>

                                              <button
                                                type="button"
                                                onClick={() => void handleOpenQrModal(sub)}
                                                className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-purple-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                                title="Показать QR-код для телефона"
                                              >
                                                <QrCode className="w-3 h-3" />
                                                <span>QR</span>
                                              </button>

                                              {subAwgConfSupported && (
                                                <button
                                                  type="button"
                                                  onClick={() => void handleDownloadAwgConf(sub)}
                                                  className="h-7 px-2 rounded-lg bg-emerald-500/14 hover:bg-emerald-500/24 text-[10.5px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                                  title="Скачать .conf файл"
                                                >
                                                  <FileDown className="w-3 h-3" />
                                                  <span>.conf</span>
                                                </button>
                                              )}

                                              {isEnigmaKeybookProtocol(sub.protocol) && (
                                                <button
                                                  type="button"
                                                  onClick={() => void handleExportEnigmaKeybook(sub)}
                                                  className={`h-7 px-2 rounded-lg text-[10.5px] font-semibold flex items-center gap-1 transition cursor-pointer whitespace-nowrap ${
                                                    isHydraProtocol(sub.protocol)
                                                      ? "bg-sky-500/14 hover:bg-sky-500/24 text-sky-300"
                                                      : "bg-amber-500/14 hover:bg-amber-500/24 text-amber-300"
                                                  }`}
                                                  title="Скачать .nvkey ключ-книгу (ZIP)"
                                                >
                                                  <Key className="w-3 h-3" />
                                                  <span>.nvkey</span>
                                                </button>
                                              )}

                                              <button
                                                type="button"
                                                onClick={() => void handleExportJson(sub)}
                                                className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-slate-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                                title="Сохранить .json конфиг"
                                              >
                                                <FileCode className="w-3 h-3" />
                                                <span>.json</span>
                                              </button>

                                              {!subPinnedOnPc && (
                                                <button
                                                  type="button"
                                                  onClick={() => void handlePinProfileOnPc(sub.id)}
                                                  className="h-7 px-2 rounded-lg bg-cyan-500/14 hover:bg-cyan-500/24 text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                                  title={isMobilePlatform ? "Добавить этот ключ в список подключений" : "Добавить этот ключ в список подключений на этом ПК"}
                                                >
                                                  <Monitor className="w-3 h-3" />
                                                  <span>{isMobilePlatform ? "Добавить" : "На ПК"}</span>
                                                </button>
                                              )}

                                              <button
                                                type="button"
                                                onClick={() => void handleDeleteProfile(sub.id, true)}
                                                className="w-7 h-7 rounded-lg bg-rose-500/12 hover:bg-rose-500/24 text-rose-300 flex items-center justify-center transition cursor-pointer shrink-0"
                                                title="Удалить этот протокол с VPS"
                                              >
                                                <Trash2 className="w-3 h-3" />
                                              </button>
                                            </div>
                                          </div>
                                        );
                                      })}
                                    </div>
                                  )}
                                </div>
                              );
                            }

                            const p = entry.profile;
                            const isAwgConfSupported =
                              p.protocol === "amneziawg" ||
                              p.protocol === "awg2" ||
                              p.protocol === "awg_quic" ||
                              p.protocol === "awg_vless" ||
                              p.protocol === "wireguard";
                            const isPinnedOnPc = isServerProfilePinnedOnPc(p);
                            const keyAct = getVpsKeyActivity(p);

                            return (
                              <div
                                key={getVpsProfileStableKey(p)}
                                className={`px-3 py-2.5 rounded-xl nv-key-row flex flex-col sm:flex-row sm:items-center justify-between gap-2.5 ${
                                  keyAct.dataFlowing
                                    ? "is-live"
                                    : keyAct.isActive
                                      ? "is-online"
                                      : ""
                                }`}
                              >
                                <div className="min-w-0 flex-1 space-y-1">
                                  <div className="flex items-center gap-2 min-w-0">
                                    {renderProtocolBadge(p.protocol, p.awg_version)}
                                    <span className="text-[12.5px] font-bold text-white truncate min-w-0">
                                      {p.name}
                                    </span>
                                    {renderVpsKeyLiveBadge(p)}
                                    {isPinnedOnPc && (
                                      <span className="text-[10px] px-1.5 py-0.5 rounded-md bg-emerald-500/12 text-emerald-300 font-semibold shrink-0 whitespace-nowrap">
                                        {isMobilePlatform ? "В списке" : "На ПК"}
                                      </span>
                                    )}
                                  </div>
                                  <div className="text-[10.5px] text-slate-400 font-mono flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                                    <span>
                                      {formatHostPort(p.server, p.port)}
                                    </span>
                                    {p.awg_local_address && (
                                      <span>• {p.awg_local_address}</span>
                                    )}
                                    {(p.created_at || activeContainer?.created_at) && (
                                      <span className="text-slate-300">
                                        • Создан: {p.created_at || activeContainer?.created_at}
                                      </span>
                                    )}
                                    <span className={keyAct.dataFlowing ? "text-emerald-300" : ""}>
                                      • ↑ {formatBytes(p.total_up_bytes || 0)} / ↓{" "}
                                      {formatBytes(p.total_down_bytes || 0)}
                                    </span>
                                  </div>
                                </div>

                                <div className="flex items-center gap-1 shrink-0 flex-wrap sm:flex-nowrap">
                                  <button
                                    type="button"
                                    onClick={() => handleCopyUri(p)}
                                    className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                    title="Скопировать ссылку-ключ"
                                  >
                                    {copiedId === p.id ? (
                                      <Check className="w-3 h-3 text-emerald-400" />
                                    ) : (
                                      <Copy className="w-3 h-3" />
                                    )}
                                    <span>URI</span>
                                  </button>

                                  <button
                                    type="button"
                                    onClick={() => void handleOpenQrModal(p)}
                                    className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-purple-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                    title="Показать QR-код для телефона"
                                  >
                                    <QrCode className="w-3 h-3" />
                                    <span>QR</span>
                                  </button>

                                  {isAwgConfSupported && (
                                    <button
                                      type="button"
                                      onClick={() => void handleDownloadAwgConf(p)}
                                      className="h-7 px-2 rounded-lg bg-emerald-500/14 hover:bg-emerald-500/24 text-[10.5px] font-semibold text-emerald-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                      title="Скачать .conf файл"
                                    >
                                      <FileDown className="w-3 h-3" />
                                      <span>.conf</span>
                                    </button>
                                  )}

                                  {isEnigmaKeybookProtocol(p.protocol) && (
                                    <button
                                      type="button"
                                      onClick={() => void handleExportEnigmaKeybook(p)}
                                      className={`h-7 px-2 rounded-lg text-[10.5px] font-semibold flex items-center gap-1 transition cursor-pointer whitespace-nowrap ${
                                        isHydraProtocol(p.protocol)
                                          ? "bg-sky-500/14 hover:bg-sky-500/24 text-sky-300"
                                          : "bg-amber-500/14 hover:bg-amber-500/24 text-amber-300"
                                      }`}
                                      title="Скачать .nvkey ключ-книгу (ZIP)"
                                    >
                                      <Key className="w-3 h-3" />
                                      <span>.nvkey</span>
                                    </button>
                                  )}

                                  <button
                                    type="button"
                                    onClick={() => void handleExportJson(p)}
                                    className="h-7 px-2 rounded-lg nv-tonal-btn text-[10.5px] font-semibold text-slate-300 flex items-center gap-1 cursor-pointer whitespace-nowrap"
                                    title="Сохранить .json конфиг"
                                  >
                                    <FileCode className="w-3 h-3" />
                                    <span>.json</span>
                                  </button>

                                  {!isPinnedOnPc && (
                                    <button
                                      type="button"
                                      onClick={() => void handlePinProfileOnPc(p.id)}
                                      className="h-7 px-2 rounded-lg bg-cyan-500/14 hover:bg-cyan-500/24 text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1 transition cursor-pointer whitespace-nowrap"
                                      title={isMobilePlatform ? "Добавить этот ключ в список подключений" : "Добавить этот ключ в список подключений на этом ПК"}
                                    >
                                      <Monitor className="w-3 h-3" />
                                      <span>{isMobilePlatform ? "Добавить" : "На ПК"}</span>
                                    </button>
                                  )}

                                  <button
                                    type="button"
                                    onClick={() => void handleDeleteProfile(p.id, true)}
                                    className="w-7 h-7 rounded-lg bg-rose-500/12 hover:bg-rose-500/24 text-rose-300 flex items-center justify-center transition cursor-pointer shrink-0"
                                    title="Удалить ключ с VPS"
                                  >
                                    <Trash2 className="w-3.5 h-3.5" />
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                          </div>
                        )}
                      </div>
                    );
                  })()}

                  {/* VIEW 3: CREATE NEW DEVICE KEY (IN CONTAINER) */}
                  {vpsAdminView === "new_key" && (() => {
                    const activeContainer = vpsContainers.find(
                      (c) => c.id === selectedAdminContainerId
                    );
                    const activeContainerKeyCount = activeContainer
                      ? buildVpsConfigEntries(
                          syncedServerProfiles.filter((p) => p.container_id === activeContainer.id)
                        ).length
                      : 0;
                    const availableCount = activeContainer
                      ? VPS_DEVICE_PROTOCOLS.filter((pk) =>
                          isProtocolAvailableInContainer(pk, activeContainer)
                        ).length
                      : 0;
                    const copyAllCreatedUris = async () => {
                      if (!lastCreatedKeys || lastCreatedKeys.created.length === 0) return;
                      const text = lastCreatedKeys.created
                        .map((p) => `${p.name}: ${p.uri}`)
                        .filter((line) => line.trim().length > 0)
                        .join("\n");
                      try {
                        await navigator.clipboard.writeText(text);
                        showNotice(
                          "success",
                          `Скопировано ссылок: ${lastCreatedKeys.created.length}`
                        );
                      } catch {
                        showNotice("error", "Не удалось скопировать ссылки в буфер обмена");
                      }
                    };

                    return (
                      <div className="space-y-3">
                        <div className="flex flex-wrap items-center justify-between gap-2 px-0.5">
                          <button
                            type="button"
                            onClick={() => setVpsAdminView("containers")}
                            className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer"
                          >
                            <ChevronLeft className="w-3.5 h-3.5" />
                            <span>Контейнеры</span>
                          </button>
                          {activeContainer && (
                            <button
                              type="button"
                              onClick={() => setVpsAdminView("container_keys")}
                              className="h-8 px-3 rounded-xl bg-indigo-500/18 hover:bg-indigo-500/28 text-[11px] font-semibold text-indigo-200 flex items-center gap-1.5 cursor-pointer transition"
                            >
                              <Key className="w-3.5 h-3.5" />
                              <span>Ключи контейнера ({activeContainerKeyCount})</span>
                            </button>
                          )}
                        </div>
                        <div className="p-4 rounded-2xl nv-vps-card space-y-3.5">
                          <div className="flex items-center gap-2.5">
                            <div className="w-9 h-9 rounded-xl bg-cyan-500/14 flex items-center justify-center text-cyan-400 shrink-0">
                              <UserPlus className="w-4 h-4" />
                            </div>
                            <div>
                              <h3 className="text-xs font-bold text-white">
                                Выпуск клиентских мульти-ключей на VPS
                              </h3>
                              <p className="text-[11px] text-slate-400">
                                Отметьте один или сразу несколько протоколов (включая гибриды) — все ключи создадутся за один проход внутри выбранного контейнера.
                              </p>
                            </div>
                          </div>

                          {vpsContainers.length > 0 && (
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-1">
                                Целевой контейнер
                              </label>
                              <select
                                value={selectedAdminContainerId}
                                onChange={(e) => {
                                  const nextId = e.target.value;
                                  setSelectedAdminContainerId(nextId);
                                  selectContainerAvailableProtocols(nextId);
                                }}
                                className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border text-xs text-white focus:border-cyan-500 focus:outline-none"
                              >
                                {vpsContainers.map((c) => (
                                  <option key={c.id} value={c.id}>
                                    {c.name} ({c.id}) — {c.protocols.join(", ") || c.runtime}
                                  </option>
                                ))}
                              </select>
                            </div>
                          )}

                          <div className="space-y-3">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-1">
                                Название устройства / клиента
                              </label>
                              <input
                                type="text"
                                placeholder="Например: iPhone, Планшет, Друг Алексей"
                                value={deviceNameInput}
                                onChange={(e) => setDeviceNameInput(e.target.value)}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter" && !creatingDevice) {
                                    void handleCreateDeviceKey();
                                  }
                                }}
                                className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border text-xs text-white focus:border-cyan-500 focus:outline-none select-text"
                              />
                            </div>

                            {/* IPv4 / IPv6 Endpoint Selector */}
                            <div className="p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 space-y-2">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="text-[11px] font-semibold text-slate-300">
                                  Адрес сервера в создаваемых конфигах:
                                </span>
                                <div className="flex items-center gap-1.5">
                                  <button
                                    type="button"
                                    onClick={() => setNewKeyUseIpv6(false)}
                                    className={`px-2.5 py-1 rounded-lg text-[10.5px] font-bold border transition cursor-pointer ${
                                      !newKeyUseIpv6
                                        ? "bg-cyan-500/20 border-cyan-400/50 text-cyan-200"
                                        : "bg-slate-900 border-slate-700 text-slate-400 hover:text-white"
                                    }`}
                                  >
                                    IPv4 ({vpsDetectedIpv4 || vpsCreds.host || "по умолчанию"})
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      setNewKeyUseIpv6(true);
                                      if (!newKeyIpv6Host.trim() && vpsDetectedIpv6) {
                                        setNewKeyIpv6Host(vpsDetectedIpv6);
                                      }
                                    }}
                                    className={`px-2.5 py-1 rounded-lg text-[10.5px] font-bold border transition cursor-pointer ${
                                      newKeyUseIpv6
                                        ? "bg-indigo-500/25 border-indigo-400/55 text-indigo-200"
                                        : "bg-slate-900 border-slate-700 text-slate-400 hover:text-white"
                                    }`}
                                  >
                                    IPv6 {vpsDetectedIpv6 ? `(${vpsDetectedIpv6.slice(0, 18)}${vpsDetectedIpv6.length > 18 ? "…" : ""})` : "(авто / вручную)"}
                                  </button>
                                </div>
                              </div>
                              {newKeyUseIpv6 && (
                                <input
                                  type="text"
                                  placeholder="Публичный IPv6 сервера (если пусто — автоопределение на VPS)"
                                  value={newKeyIpv6Host}
                                  onChange={(e) => setNewKeyIpv6Host(e.target.value)}
                                  className="w-full px-2.5 py-1.5 rounded-lg bg-[#111827] border border-indigo-500/35 text-[11px] text-white font-mono focus:border-indigo-400 focus:outline-none select-text"
                                />
                              )}
                            </div>

                            <div>
                              <div className="flex flex-wrap items-center justify-between gap-2 mb-1.5">
                                <label className="text-[11px] text-slate-400">
                                  Протоколы ключей (выбрано:{" "}
                                  <b className="text-cyan-300">{selectedDeviceProtocols.length}</b>)
                                </label>
                                <div className="flex items-center gap-1.5 flex-wrap">
                                  {activeContainer && availableCount > 0 && (
                                    <button
                                      type="button"
                                      onClick={() => selectContainerAvailableProtocols()}
                                      className="px-2 py-0.5 rounded-md bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-[10px] font-semibold text-cyan-300 cursor-pointer transition"
                                    >
                                      Доступные ({availableCount})
                                    </button>
                                  )}
                                  <button
                                    type="button"
                                    onClick={() =>
                                      setSelectedDeviceProtocols([...VPS_DEVICE_PROTOCOLS])
                                    }
                                    className="px-2 py-0.5 rounded-md bg-slate-800 hover:bg-slate-700 border text-[10px] font-semibold text-slate-300 cursor-pointer transition"
                                  >
                                    Все ({VPS_DEVICE_PROTOCOLS.length})
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => setSelectedDeviceProtocols([])}
                                    className="px-2 py-0.5 rounded-md bg-slate-800 hover:bg-slate-700 border text-[10px] font-semibold text-slate-400 cursor-pointer transition"
                                  >
                                    Сбросить
                                  </button>
                                </div>
                              </div>

                              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                                {VPS_DEVICE_PROTOCOLS.map((protoKey) => {
                                  const meta = getProtocolMeta(protoKey);
                                  const isSelected = selectedDeviceProtocols.includes(protoKey);
                                  const isAvailable = isProtocolAvailableInContainer(
                                    protoKey,
                                    activeContainer
                                  );
                                  return (
                                    <button
                                      key={protoKey}
                                      type="button"
                                      onClick={() => toggleDeviceProtocol(protoKey)}
                                      style={{
                                        background: isSelected
                                          ? "var(--bg-card, #111827)"
                                          : "var(--bg-card-alt, #0b101d)",
                                        borderColor: isSelected
                                          ? isLightTheme
                                            ? LIGHT_PROTOCOL_COLORS[meta.id]?.border || meta.border
                                            : meta.border
                                          : "var(--border-card, rgba(51, 65, 85, 0.55))",
                                      }}
                                      className={`relative overflow-hidden p-2.5 pl-3.5 rounded-xl border text-left transition cursor-pointer flex flex-col gap-1 ${
                                        activeContainer && !isAvailable && !isSelected
                                          ? "opacity-65 hover:opacity-100"
                                          : ""
                                      }`}
                                    >
                                      <span
                                        style={{
                                          background: meta.isHybrid ? meta.gradientLine : meta.accent,
                                        }}
                                        className="absolute left-0 top-0 bottom-0 w-1"
                                      />
                                      <div className="flex items-center justify-between gap-1.5">
                                        <span className="text-xs font-bold text-white flex items-center gap-1.5 min-w-0">
                                          <span
                                            className={`w-3.5 h-3.5 rounded border flex items-center justify-center shrink-0 transition ${
                                              isSelected
                                                ? "bg-cyan-500 border-cyan-400 text-white keep-white"
                                                : "border-slate-600 bg-transparent"
                                            }`}
                                          >
                                            {isSelected && <Check className="w-2.5 h-2.5" />}
                                          </span>
                                          <span
                                            style={{
                                              background: meta.isHybrid
                                                ? meta.gradientLine
                                                : meta.accent,
                                            }}
                                            className="w-2 h-2 rounded-full shrink-0"
                                          />
                                          <span className="truncate">{meta.label}</span>
                                        </span>
                                        <span
                                          style={getProtocolBadgeStyle(meta, isLightTheme)}
                                          className="text-[9px] px-1.5 py-0.5 rounded border font-mono font-bold shrink-0"
                                        >
                                          {meta.shortBadge}
                                        </span>
                                      </div>
                                      <p className="protocol-card-desc text-[10.5px] leading-snug">
                                        {meta.description}
                                      </p>
                                      {activeContainer && (
                                        <div className="flex items-center justify-end">
                                          <span
                                            className={`text-[9px] font-mono px-1.5 py-0.2 rounded ${
                                              isAvailable
                                                ? "text-emerald-400"
                                                : "text-slate-500"
                                            }`}
                                          >
                                            {isAvailable
                                              ? "● активен в контейнере"
                                              : "○ создастся автоматически"}
                                          </span>
                                        </div>
                                      )}
                                    </button>
                                  );
                                })}
                              </div>
                            </div>
                          </div>

                          <button
                            type="button"
                            onClick={() => void handleCreateDeviceKey()}
                            disabled={
                              creatingDevice ||
                              vpsContainers.length === 0 ||
                              selectedDeviceProtocols.length === 0
                            }
                            className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-50 text-xs font-bold text-white shadow-lg shadow-cyan-500/20 flex items-center justify-center gap-2 transition cursor-pointer keep-white"
                          >
                            {creatingDevice ? (
                              <RefreshCw className="w-4 h-4 animate-spin" />
                            ) : (
                              <QrCode className="w-4 h-4" />
                            )}
                            <span>
                              {creatingDevice
                                ? `Генерация ключей (${selectedDeviceProtocols.length}) и перезапуск контейнера...`
                                : selectedDeviceProtocols.length > 1
                                ? `Создать мульти-ключи (${selectedDeviceProtocols.length})`
                                : "Создать ключ и показать QR"}
                            </span>
                          </button>
                        </div>

                        {lastCreatedKeys &&
                          (lastCreatedKeys.created.length > 0 ||
                            lastCreatedKeys.skipped.length > 0) && (
                            <div className="p-3.5 rounded-2xl bg-[#111827] border space-y-2.5">
                              <div className="flex flex-wrap items-center justify-between gap-2">
                                <span className="text-xs font-bold text-white flex items-center gap-1.5 flex-wrap">
                                  <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                                  <span>
                                    Созданные ключи ({lastCreatedKeys.created.length})
                                  </span>
                                  {lastCreatedKeys.created.length > 1 && (
                                    <span className="text-[10px] px-1.5 py-0.5 rounded-md bg-indigo-500/20 text-indigo-300 border border-indigo-500/40 font-bold inline-flex items-center gap-1">
                                      <Layers className="w-3 h-3" />
                                      <span>МУЛЬТИ ×{lastCreatedKeys.created.length}</span>
                                    </span>
                                  )}
                                </span>
                                {lastCreatedKeys.created.length > 1 && (() => {
                                  const multiName =
                                    lastCreatedKeys.created[0]?.multi_group_name ||
                                    "NeuroVeil_Multi";
                                  return (
                                    <div className="flex items-center gap-1.5 flex-wrap">
                                      <button
                                        type="button"
                                        onClick={() => void copyAllCreatedUris()}
                                        className="px-2.5 py-1 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 text-[11px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer transition"
                                      >
                                        <Copy className="w-3 h-3" />
                                        <span>Скопировать все ссылки</span>
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleExportMultiJson(
                                            lastCreatedKeys.created,
                                            multiName
                                          )
                                        }
                                        className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                                        title="Скачать единый мульти-протокол (.json для sing-box / NeuroVeil)"
                                      >
                                        <FileCode className="w-3 h-3" />
                                        <span>.json (Мульти)</span>
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() =>
                                          void handleExportMultiZip(
                                            lastCreatedKeys.created,
                                            multiName
                                          )
                                        }
                                        className="px-2.5 py-1 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/30 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 cursor-pointer transition"
                                        title="Скачать пакет мульти-протокола (.zip: .conf + .json + URI)"
                                      >
                                        <Archive className="w-3 h-3" />
                                        <span>.zip (Пакет)</span>
                                      </button>
                                    </div>
                                  );
                                })()}
                              </div>

                              {lastCreatedKeys.created.length > 0 && (
                                <div className="space-y-2">
                                  {lastCreatedKeys.created.map((p) => {
                                    const isAwgConfSupported =
                                      p.protocol === "amneziawg" ||
                                      p.protocol === "awg2" ||
                                      p.protocol === "awg_quic" ||
                                      p.protocol === "awg_vless" ||
                                      p.protocol === "wireguard";
                                    return (
                                      <div
                                        key={p.id}
                                        className="p-2.5 rounded-xl bg-[#0b101d] border flex flex-col sm:flex-row sm:items-center justify-between gap-2"
                                      >
                                        <div className="min-w-0 flex items-center gap-2 flex-wrap">
                                          {renderProtocolBadge(p.protocol, p.awg_version)}
                                          <span className="text-xs font-bold text-white truncate">
                                            {p.name}
                                          </span>
                                          <span className="text-[10px] font-mono text-slate-400">
                                            {p.server}:{p.port}
                                          </span>
                                        </div>
                                        <div className="flex items-center gap-1.5 flex-wrap min-w-0 max-w-full">
                                          <button
                                            type="button"
                                            onClick={() => handleCopyUri(p)}
                                            className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-[11px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer transition"
                                          >
                                            {copiedId === p.id ? (
                                              <Check className="w-3 h-3 text-emerald-400" />
                                            ) : (
                                              <Copy className="w-3 h-3" />
                                            )}
                                            <span>URI</span>
                                          </button>
                                          <button
                                            type="button"
                                            onClick={() => void handleOpenQrModal(p)}
                                            className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-[11px] font-semibold text-purple-300 flex items-center gap-1 cursor-pointer transition"
                                          >
                                            <QrCode className="w-3 h-3" />
                                            <span>QR</span>
                                          </button>
                                          {isAwgConfSupported && (
                                            <button
                                              type="button"
                                              onClick={() => void handleDownloadAwgConf(p)}
                                              className="px-2 py-1 rounded-lg bg-emerald-500/15 hover:bg-emerald-500/25 border border-emerald-500/30 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 cursor-pointer transition"
                                            >
                                              <FileDown className="w-3 h-3" />
                                              <span>.conf</span>
                                            </button>
                                          )}
                                          {isEnigmaKeybookProtocol(p.protocol) && (
                                            <button
                                              type="button"
                                              onClick={() => void handleExportEnigmaKeybook(p)}
                                              className={`px-2 py-1 rounded-lg border text-[11px] font-semibold flex items-center gap-1 cursor-pointer transition ${
                                                isHydraProtocol(p.protocol)
                                                  ? "bg-sky-500/15 hover:bg-sky-500/25 border-sky-500/35 text-sky-300"
                                                  : "bg-amber-500/15 hover:bg-amber-500/25 border-amber-500/35 text-amber-300"
                                              }`}
                                              title="Скачать .nvkey ключ-книгу (ZIP)"
                                            >
                                              <Key className="w-3 h-3" />
                                              <span>.nvkey</span>
                                            </button>
                                          )}
                                          <button
                                            type="button"
                                            onClick={() => void handleExportJson(p)}
                                            className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-[11px] font-semibold text-slate-300 flex items-center gap-1 cursor-pointer transition"
                                          >
                                            <FileCode className="w-3 h-3" />
                                            <span>.json</span>
                                          </button>
                                        </div>
                                      </div>
                                    );
                                  })}
                                </div>
                              )}

                              {lastCreatedKeys.skipped.length > 0 && (
                                <div className="p-2.5 rounded-xl bg-amber-500/10 border border-amber-500/30 text-[11px] text-amber-300 space-y-1">
                                  <div className="font-bold">Пропущенные протоколы:</div>
                                  {lastCreatedKeys.skipped.map((reason, idx) => (
                                    <div key={idx}>• {reason}</div>
                                  ))}
                                </div>
                              )}
                            </div>
                          )}
                      </div>
                    );
                  })()}

                  {/* VIEW 4: TRAFFIC FILTER (ipset/iptables + GeoIP + Domains + Exceptions) */}
                  {vpsAdminView === "traffic_filter" && (() => {
                    const allowDomCount = parseRoutingListText(vpsFilterAllowDomainsText).length;
                    const allowIpCount = parseRoutingListText(vpsFilterAllowIpsText).length;
                    const blockDomCount = parseRoutingListText(vpsFilterBlockDomainsText).length;
                    const blockIpCount = parseRoutingListText(vpsFilterBlockIpsText).length;
                    const busyAny = vpsFilterApplying || vpsFilterUpdatingZones;

                    return (
                      <div className="space-y-3 min-w-0">
                        {/* Section Header */}
                        <div className="p-3.5 rounded-2xl nv-vps-card flex flex-wrap items-center justify-between gap-2.5">
                          <div className="flex items-center gap-2.5 min-w-0">
                            <button
                              type="button"
                              onClick={() => setVpsAdminView("containers")}
                              className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer shrink-0"
                            >
                              <ChevronLeft className="w-3.5 h-3.5" />
                              <span>Контейнеры</span>
                            </button>
                            <div className="min-w-0">
                              <div className="text-xs font-extrabold text-white flex items-center gap-2 flex-wrap">
                                <span>Фильтр исходящего трафика</span>
                                <span
                                  className={`text-[10px] px-2 py-0.5 rounded-full font-bold ${
                                    vpsFilterDraft.enabled
                                      ? "bg-emerald-500/18 text-emerald-300"
                                      : "bg-slate-700/60 text-slate-300"
                                  }`}
                                >
                                  {vpsFilterDraft.enabled ? "Активен" : "Выключен"}
                                </span>
                              </div>
                              <div className="text-[10.5px] text-slate-400 mt-0.5">
                                Управление ядром ipset / iptables, базой GeoIP, доменами и исключениями на VPS
                              </div>
                            </div>
                          </div>

                          <div className="flex items-center gap-1.5 flex-wrap shrink-0">
                            <button
                              type="button"
                              disabled={vpsFilterLoading || busyAny}
                              onClick={() => void handleLoadVpsTrafficFilter(false)}
                              className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
                              title="Перечитать текущий статус ipset, iptables, GeoIP и исключений с VPS"
                            >
                              <RefreshCw
                                className={`w-3.5 h-3.5 ${vpsFilterLoading ? "animate-spin" : ""}`}
                              />
                              <span>Статус</span>
                            </button>
                            <button
                              type="button"
                              disabled={busyAny}
                              onClick={() =>
                                void handleApplyVpsTrafficFilter({
                                  overrideEnabled: !vpsFilterDraft.enabled,
                                })
                              }
                              className={`h-8 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-45 transition ${
                                vpsFilterDraft.enabled
                                  ? "bg-rose-500/18 hover:bg-rose-500/28 text-rose-200"
                                  : "bg-emerald-500/20 hover:bg-emerald-500/30 text-emerald-200"
                              }`}
                            >
                              <Power className="w-3.5 h-3.5" />
                              <span>
                                {vpsFilterDraft.enabled ? "Выключить фильтр" : "Включить фильтр"}
                              </span>
                            </button>
                          </div>
                        </div>

                        {/* 3-Layer Diagnostics & Layer Toggles */}
                        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                          {/* Layer 1: Kernel ipset / iptables */}
                          <div className="p-3 rounded-2xl nv-vps-card space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-[11px] font-bold text-white flex items-center gap-1.5">
                                <ShieldCheck className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                                <span>ipset / iptables</span>
                              </span>
                              <label className="inline-flex items-center gap-1.5 text-[10px] text-slate-300 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={vpsFilterDraft.enable_kernel_ipset}
                                  onChange={(e) =>
                                    setVpsFilterDraft((prev) => ({
                                      ...prev,
                                      enable_kernel_ipset: e.target.checked,
                                    }))
                                  }
                                />
                                <span>Вкл</span>
                              </label>
                            </div>
                            <div className="text-[10.5px] text-slate-300 space-y-1 font-mono">
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">IPv4 / IPv6:</span>
                                <span className="text-white">
                                  {vpsFilterStatus?.ipset_v4_entries ?? 0} /{" "}
                                  {vpsFilterStatus?.ipset_v6_entries ?? 0}
                                </span>
                              </div>
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">Белый список:</span>
                                <span className="text-emerald-300">
                                  {(vpsFilterStatus?.ipset_allow_v4_entries ?? 0) +
                                    (vpsFilterStatus?.ipset_allow_v6_entries ?? 0)}
                                </span>
                              </div>
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">Правила ядра:</span>
                                <span
                                  className={
                                    vpsFilterStatus?.iptables_v4_active
                                      ? "text-emerald-300"
                                      : "text-slate-500"
                                  }
                                >
                                  {vpsFilterStatus?.iptables_v4_active ? "Активны" : "Неактивны"}
                                </span>
                              </div>
                              {vpsFilterStatus?.zone_updated_at && (
                                <div className="text-[9.5px] text-slate-500 truncate">
                                  База: {vpsFilterStatus.zone_updated_at}
                                </div>
                              )}
                            </div>
                            <button
                              type="button"
                              disabled={busyAny || !vpsFilterDraft.enabled}
                              onClick={() =>
                                void handleApplyVpsTrafficFilter({ forceZoneUpdate: true })
                              }
                              className="w-full py-1.5 px-2.5 rounded-xl nv-tonal-btn text-[10.5px] font-semibold text-cyan-300 flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-45"
                              title="Принудительно скачать свежие IP-зоны и обновить ipset + GeoIP"
                            >
                              <RefreshCw
                                className={`w-3 h-3 ${vpsFilterUpdatingZones ? "animate-spin" : ""}`}
                              />
                              <span>
                                {vpsFilterUpdatingZones ? "Обновление баз..." : "Обновить базы IP"}
                              </span>
                            </button>
                          </div>

                          {/* Layer 2: GeoIP (sing-box) */}
                          <div className="p-3 rounded-2xl nv-vps-card space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-[11px] font-bold text-white flex items-center gap-1.5">
                                <Globe className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                                <span>GeoIP (sing-box)</span>
                              </span>
                              <label className="inline-flex items-center gap-1.5 text-[10px] text-slate-300 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={vpsFilterDraft.enable_geoip}
                                  onChange={(e) =>
                                    setVpsFilterDraft((prev) => ({
                                      ...prev,
                                      enable_geoip: e.target.checked,
                                    }))
                                  }
                                />
                                <span>Вкл</span>
                              </label>
                            </div>
                            <div className="text-[10.5px] text-slate-300 space-y-1 font-mono">
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">База .srs:</span>
                                <span
                                  className={
                                    vpsFilterStatus?.geoip_srs_present
                                      ? "text-emerald-300"
                                      : "text-amber-300"
                                  }
                                >
                                  {vpsFilterStatus?.geoip_srs_present
                                    ? `${Math.max(1, Math.round((vpsFilterStatus.geoip_srs_size || 0) / 1024))} КБ`
                                    : "Нет файла"}
                                </span>
                              </div>
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">Контейнеров:</span>
                                <span className="text-white">
                                  {vpsFilterStatus?.singbox_containers_filtered ?? 0} /{" "}
                                  {vpsFilterStatus?.singbox_containers_total ?? 0}
                                </span>
                              </div>
                            </div>
                            <div className="text-[10px] text-slate-400 leading-snug pt-0.5">
                              Включает <code className="font-mono text-slate-300">sniff</code> и{" "}
                              <code className="font-mono text-slate-300">resolve</code> до проверки GeoIP; исключения проверяются первыми.
                            </div>
                          </div>

                          {/* Layer 3: Domains (sing-box + Veil / Obscure) */}
                          <div className="p-3 rounded-2xl nv-vps-card space-y-2">
                            <div className="flex items-center justify-between gap-2">
                              <span className="text-[11px] font-bold text-white flex items-center gap-1.5">
                                <Sliders className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                                <span>Доменный фильтр</span>
                              </span>
                              <label className="inline-flex items-center gap-1.5 text-[10px] text-slate-300 cursor-pointer">
                                <input
                                  type="checkbox"
                                  checked={vpsFilterDraft.enable_domains}
                                  onChange={(e) =>
                                    setVpsFilterDraft((prev) => ({
                                      ...prev,
                                      enable_domains: e.target.checked,
                                    }))
                                  }
                                />
                                <span>Вкл</span>
                              </label>
                            </div>
                            <div className="text-[10.5px] text-slate-300 space-y-1 font-mono">
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">Veil / Obscure:</span>
                                <span className="text-white">
                                  {vpsFilterStatus?.veil_services_filtered ?? 0} /{" "}
                                  {vpsFilterStatus?.veil_services_total ?? 0}
                                </span>
                              </div>
                              <div className="flex items-center justify-between">
                                <span className="text-slate-400">Исключений:</span>
                                <span className="text-emerald-300">
                                  {allowDomCount} дом. • {allowIpCount} IP
                                </span>
                              </div>
                            </div>
                            <div className="text-[10px] text-slate-400 leading-snug pt-0.5">
                              Домены из исключений автоматически резолвятся в белый список{" "}
                              <code className="font-mono text-slate-300">ipset</code> каждые 30 мин.
                            </div>
                          </div>
                        </div>

                        {/* Exceptions (Allowlist) */}
                        <div className="p-3.5 rounded-2xl nv-vps-card space-y-3">
                          <div className="flex items-center justify-between gap-2 flex-wrap">
                            <div className="text-xs font-bold text-emerald-300 flex items-center gap-1.5">
                              <CheckCircle2 className="w-4 h-4 shrink-0" />
                              <span>Исключения (разрешить через VPS в обход фильтра)</span>
                            </div>
                            <span className="text-[10px] text-slate-400">
                              По одному значению на строку
                            </span>
                          </div>

                          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                            <div className="space-y-1.5 min-w-0">
                              <div className="flex items-center justify-between gap-2">
                                <label className="text-[11px] font-semibold text-slate-200">
                                  Исключения по доменам
                                </label>
                                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-emerald-500/14 text-emerald-300">
                                  {allowDomCount}
                                </span>
                              </div>
                              <textarea
                                rows={4}
                                value={vpsFilterAllowDomainsText}
                                onChange={(e) => setVpsFilterAllowDomainsText(e.target.value)}
                                placeholder={"example.com\napi.service.org\nsubdomain.site.net"}
                                className="w-full p-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-emerald-500/60 text-xs font-mono text-emerald-200 placeholder-slate-500 focus:outline-none select-text resize-y"
                              />
                              <p className="text-[10px] text-slate-400 leading-snug">
                                Пропускаются в <code className="font-mono">sing-box</code> и{" "}
                                <code className="font-mono">Veil/Obscure</code>, а их IPv4/IPv6 попадают в{" "}
                                <code className="font-mono">ipset ACCEPT</code> перед блокировкой.
                              </p>
                            </div>

                            <div className="space-y-1.5 min-w-0">
                              <div className="flex items-center justify-between gap-2">
                                <label className="text-[11px] font-semibold text-slate-200">
                                  Исключения по IP / CIDR
                                </label>
                                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-emerald-500/14 text-emerald-300">
                                  {allowIpCount}
                                </span>
                              </div>
                              <textarea
                                rows={4}
                                value={vpsFilterAllowIpsText}
                                onChange={(e) => setVpsFilterAllowIpsText(e.target.value)}
                                placeholder={"1.2.3.4\n5.6.7.0/24\n2a00:1450::/32"}
                                className="w-full p-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-emerald-500/60 text-xs font-mono text-emerald-200 placeholder-slate-500 focus:outline-none select-text resize-y"
                              />
                              <p className="text-[10px] text-slate-400 leading-snug">
                                Добавляются в белый список <code className="font-mono">ipset</code> (правило{" "}
                                <code className="font-mono">ACCEPT</code> выше <code className="font-mono">REJECT</code>) и в{" "}
                                <code className="font-mono">direct</code>-правило <code className="font-mono">sing-box</code>.
                              </p>
                            </div>
                          </div>
                        </div>

                        {/* Custom Extra Blocks */}
                        <div className="p-3.5 rounded-2xl nv-vps-card space-y-3">
                          <div className="flex items-center justify-between gap-2 flex-wrap">
                            <div className="text-xs font-bold text-amber-300 flex items-center gap-1.5">
                              <ShieldAlert className="w-4 h-4 shrink-0" />
                              <span>Дополнительные правила блокировки (опционально)</span>
                            </div>
                            <span className="text-[10px] text-slate-400">
                              Свои домены и подсети сверх базового фильтра
                            </span>
                          </div>

                          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                            <div className="space-y-1.5 min-w-0">
                              <div className="flex items-center justify-between gap-2">
                                <label className="text-[11px] font-semibold text-slate-200">
                                  Заблокировать домены
                                </label>
                                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-amber-500/14 text-amber-300">
                                  {blockDomCount}
                                </span>
                              </div>
                              <textarea
                                rows={3}
                                value={vpsFilterBlockDomainsText}
                                onChange={(e) => setVpsFilterBlockDomainsText(e.target.value)}
                                placeholder={"telemetry.example.com\ntracker.net"}
                                className="w-full p-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-amber-500/60 text-xs font-mono text-amber-200 placeholder-slate-500 focus:outline-none select-text resize-y"
                              />
                            </div>

                            <div className="space-y-1.5 min-w-0">
                              <div className="flex items-center justify-between gap-2">
                                <label className="text-[11px] font-semibold text-slate-200">
                                  Заблокировать IP / CIDR
                                </label>
                                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-amber-500/14 text-amber-300">
                                  {blockIpCount}
                                </span>
                              </div>
                              <textarea
                                rows={3}
                                value={vpsFilterBlockIpsText}
                                onChange={(e) => setVpsFilterBlockIpsText(e.target.value)}
                                placeholder={"203.0.113.10\n198.51.100.0/24"}
                                className="w-full p-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-amber-500/60 text-xs font-mono text-amber-200 placeholder-slate-500 focus:outline-none select-text resize-y"
                              />
                            </div>
                          </div>
                        </div>

                        {/* Live Rule Checker + Save & Apply */}
                        <div className="p-3.5 rounded-2xl nv-vps-card space-y-2.5">
                          <div className="flex flex-wrap items-center gap-2">
                            <input
                              type="text"
                              value={vpsFilterCheckInput}
                              onChange={(e) => setVpsFilterCheckInput(e.target.value)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter" && !vpsFilterCheckBusy) {
                                  void handleCheckVpsTrafficFilterTarget();
                                }
                              }}
                              placeholder="Проверить домен или IP на VPS (например: example.com или 77.88.55.88)"
                              className="flex-1 min-w-[200px] px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-cyan-500/60 text-xs font-mono text-white placeholder-slate-500 focus:outline-none select-text"
                            />
                            <button
                              type="button"
                              disabled={vpsFilterCheckBusy || !vpsFilterCheckInput.trim()}
                              onClick={() => void handleCheckVpsTrafficFilterTarget()}
                              className="h-9 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer disabled:opacity-45 shrink-0"
                            >
                              <Activity
                                className={`w-3.5 h-3.5 ${vpsFilterCheckBusy ? "animate-pulse" : ""}`}
                              />
                              <span>{vpsFilterCheckBusy ? "Проверка..." : "Проверить"}</span>
                            </button>
                            <button
                              type="button"
                              disabled={busyAny}
                              onClick={() => void handleApplyVpsTrafficFilter({ forceZoneUpdate: false })}
                              className="h-9 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-45 text-xs font-extrabold text-white flex items-center gap-1.5 cursor-pointer shadow-md shadow-cyan-500/20 shrink-0 keep-white"
                            >
                              {vpsFilterApplying ? (
                                <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                              ) : (
                                <CheckCircle2 className="w-3.5 h-3.5" />
                              )}
                              <span>
                                {vpsFilterApplying ? "Применение на VPS..." : "Сохранить и применить"}
                              </span>
                            </button>
                          </div>

                          {vpsFilterCheckResult && (
                            <div
                              className={`p-2.5 rounded-xl text-[11px] space-y-1 border ${
                                vpsFilterCheckResult.verdict === "allowed_exception"
                                  ? "bg-emerald-500/12 border-emerald-500/35 text-emerald-200"
                                  : vpsFilterCheckResult.verdict === "blocked"
                                  ? "bg-rose-500/12 border-rose-500/35 text-rose-200"
                                  : "bg-cyan-500/10 border-cyan-500/30 text-cyan-200"
                              }`}
                            >
                              <div className="flex items-center justify-between gap-2 flex-wrap">
                                <span className="font-mono font-bold">
                                  {vpsFilterCheckResult.target}
                                </span>
                                <span className="text-[10px] font-bold uppercase">
                                  {vpsFilterCheckResult.verdict === "allowed_exception"
                                    ? "Разрешён (исключение)"
                                    : vpsFilterCheckResult.verdict === "blocked"
                                    ? "Заблокирован"
                                    : "Прямой доступ"}
                                </span>
                              </div>
                              <div>{vpsFilterCheckResult.details}</div>
                              {vpsFilterCheckResult.resolved_ips.length > 0 && (
                                <div className="text-[10px] font-mono opacity-85">
                                  IP: {vpsFilterCheckResult.resolved_ips.join(", ")}
                                </div>
                              )}
                            </div>
                          )}
                        </div>
                      </div>
                    );
                  })()}
                </div>
            </div>
          ))
  );
});
