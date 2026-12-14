import React, { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  Check,
  Crown,
  Globe,
  Key,
  Lock,
  LogOut,
  Power,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  X,
  Zap,
} from "lucide-react";
import {
  PremiumPlan,
  PremiumServerPublic,
  PremiumSubscriptionState,
  RoutingConfig,
  VpnStatus,
} from "../types";
import { getProtocolBadgeStyle, getProtocolMeta } from "../utils/protocols";

// === ТАРИФЫ И URL API ПО УМОЛЧАНИЮ (редактируются прямо в коде клиента) ===
export const DEFAULT_PREMIUM_API_URL = "";

export interface BuyLocationOption {
  id: string;
  name: string;
  country_code: string;
  city: string;
  online: boolean;
  load_percent: number;
  protocols: string[];
}

export const PREMIUM_PLANS: PremiumPlan[] = [
  {
    id: "plan_1m",
    name: "1 месяц",
    price: "299 ₽",
    period: "30 дней",
    duration_days: 30,
    max_devices: 3,
    badge: "",
    features: [
      "Выделенный премиум-сервер без настройки VPS",
      "Высокая скорость без лимита трафика",
      "Поддержка раздельного туннелирования",
    ],
  },
  {
    id: "plan_3m",
    name: "3 месяца",
    price: "749 ₽",
    period: "90 дней",
    duration_days: 90,
    max_devices: 5,
    badge: "Популярный",
    features: [
      "Экономия 17% от базового тарифа",
      "Приоритетные каналы и автообход DPI",
      "Поддержка раздельного туннелирования",
    ],
  },
  {
    id: "plan_12m",
    name: "1 год",
    price: "2 490 ₽",
    period: "365 дней",
    duration_days: 365,
    max_devices: 7,
    badge: "Выгодно -30%",
    features: [
      "Максимальная скидка на весь год",
      "Защищённые конфигурации с автообновлением",
      "Приоритетная поддержка",
    ],
  },
];

interface PremiumTabProps {
  premium: PremiumSubscriptionState;
  status: VpnStatus;
  routing: RoutingConfig;
  isLightTheme: boolean;
  onPremiumUpdated: (next: PremiumSubscriptionState) => void;
  onStatusUpdated: (next: VpnStatus) => void;
  onDisconnect: () => Promise<void>;
  showNotice: (type: "success" | "error" | "info", text: string) => void;
}

function countryCodeToFlag(code: string): string {
  const clean = (code || "").trim().toUpperCase();
  if (clean.length !== 2 || !/^[A-Z]{2}$/.test(clean)) return "🌐";
  const base = 0x1f1e6;
  return String.fromCodePoint(
    base + (clean.charCodeAt(0) - 65),
    base + (clean.charCodeAt(1) - 65)
  );
}

function formatExpiryDate(iso: string): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("ru-RU", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  });
}

function getCompactProtocolName(proto: string): string {
  const p = (proto || "").trim().toLowerCase();
  switch (p) {
    case "veil":
    case "veil_quic":
      return "Veil";
    case "obscure":
    case "obscure_h2":
    case "obscure_split":
      return "Obscure";
    case "enigma_v2":
    case "hydra":
      return "Hydra v2";
    case "vless":
      return "VLESS";
    case "amneziawg":
      return "Amnezia";
    case "awg_vless":
      return "AWG+VLESS";
    case "enigma":
      return "Enigma v1";
    case "hysteria2":
      return "Hysteria 2";
    case "wireguard":
      return "WireGuard";
    default:
      return getProtocolMeta(proto).label;
  }
}

export const PremiumTab: React.FC<PremiumTabProps> = ({
  premium,
  status,
  routing,
  isLightTheme,
  onPremiumUpdated,
  onStatusUpdated,
  onDisconnect,
  showNotice,
}) => {
  const [apiUrlInput, setApiUrlInput] = useState(premium.api_url || DEFAULT_PREMIUM_API_URL);
  const [keyInput, setKeyInput] = useState("");
  const [busyAction, setBusyAction] = useState<
    "idle" | "activating" | "syncing" | "pinging" | "logout" | "connecting"
  >("idle");
  const [connectingProfileId, setConnectingProfileId] = useState<string | null>(null);
  const [selectedProtoFilter, setSelectedProtoFilter] = useState<string>("all");
  const [selectedServerProtoMap, setSelectedServerProtoMap] = useState<Record<string, string>>({});

  // Buy Subscription configurator modal state (live locations synced via X-Client-Token)
  const [showBuyModal, setShowBuyModal] = useState(false);
  const [buyPlanId, setBuyPlanId] = useState<string>(PREMIUM_PLANS[0]?.id || "plan_1m");
  const [buyLocationId, setBuyLocationId] = useState<string>("");
  const [buyProtocol, setBuyProtocol] = useState<string>("");
  const [buyBusy, setBuyBusy] = useState(false);
  const [catalogServers, setCatalogServers] = useState<PremiumServerPublic[]>([]);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);

  const isActive = premium.status === "active";
  const resolvedDefaultApiUrl = (DEFAULT_PREMIUM_API_URL || premium.api_url || "").trim();

  const fetchLiveCatalog = async (overrideUrl?: string) => {
    const urlToUse = (overrideUrl ?? apiUrlInput ?? resolvedDefaultApiUrl ?? "").trim();
    if (!urlToUse) {
      setCatalogServers([]);
      setCatalogError("Не указан адрес Premium API. Введите адрес сервера для синхронизации локаций.");
      return;
    }
    setCatalogLoading(true);
    setCatalogError(null);
    try {
      const liveServers = await invoke<PremiumServerPublic[]>("premium_fetch_catalog", {
        apiUrl: urlToUse,
      });
      setCatalogServers(liveServers || []);
      if (liveServers && liveServers.length > 0) {
        setBuyLocationId((prev) => {
          const valid = liveServers.find((s) => s.id === prev);
          const chosen = valid || liveServers[0];
          setBuyProtocol((prevProto) => {
            const protos = chosen.protocols || [];
            if (protos.some((p) => p.toLowerCase() === prevProto.toLowerCase())) {
              return prevProto;
            }
            return (protos[0] || "").toLowerCase();
          });
          return chosen.id;
        });
      } else {
        setBuyLocationId("");
        setBuyProtocol("");
      }
    } catch (err: any) {
      setCatalogError(String(err));
    } finally {
      setCatalogLoading(false);
    }
  };

  useEffect(() => {
    if (resolvedDefaultApiUrl) {
      void fetchLiveCatalog(resolvedDefaultApiUrl);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [resolvedDefaultApiUrl]);

  const buyLocations: BuyLocationOption[] = useMemo(() => {
    const source = catalogServers.length > 0 ? catalogServers : premium.servers || [];
    return source.map((s) => ({
      id: s.id,
      name: s.country_name || s.name,
      country_code: s.country_code,
      city: s.city,
      online: s.online,
      load_percent: s.load_percent,
      protocols: s.protocols || [],
    }));
  }, [catalogServers, premium.servers]);

  const activeBuyLocation = useMemo(
    () => buyLocations.find((l) => l.id === buyLocationId) || buyLocations[0] || null,
    [buyLocations, buyLocationId]
  );

  const availableBuyProtocols = useMemo(
    () => activeBuyLocation?.protocols || [],
    [activeBuyLocation]
  );

  const activeBuyPlan = useMemo(
    () => PREMIUM_PLANS.find((p) => p.id === buyPlanId) || PREMIUM_PLANS[0],
    [buyPlanId]
  );

  const handleOpenBuyModal = () => {
    setBuyPlanId(PREMIUM_PLANS[0]?.id || "plan_1m");
    setShowBuyModal(true);
    void fetchLiveCatalog();
  };

  const handleConfirmBuyOrder = async () => {
    const chosenProto = (buyProtocol || availableBuyProtocols[0] || "").trim().toLowerCase();
    if (!activeBuyLocation || !chosenProto || !activeBuyPlan) {
      showNotice("error", "Выберите тариф, локацию и протокол");
      return;
    }
    const urlToUse = (apiUrlInput || resolvedDefaultApiUrl || "").trim();
    if (!urlToUse) {
      showNotice("error", "Не указан адрес сервера Premium API");
      return;
    }
    setBuyBusy(true);
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_order_and_activate", {
        apiUrl: urlToUse,
        planName: activeBuyPlan.name,
        durationDays: activeBuyPlan.duration_days || 30,
        serverId: activeBuyLocation.id,
        protocol: chosenProto,
      });
      onPremiumUpdated(next);
      setShowBuyModal(false);
      showNotice(
        "success",
        `Подписка «${activeBuyPlan.name}» активирована! Протокол ${getProtocolMeta(chosenProto).label} (${activeBuyLocation.name}) добавлен в общий список.`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBuyBusy(false);
    }
  };

  const availableProtocols = useMemo(() => {
    const set = new Set<string>();
    for (const p of premium.safe_profiles || []) {
      if (p.protocol) set.add(p.protocol);
    }
    return Array.from(set);
  }, [premium.safe_profiles]);

  const filteredServers = useMemo(() => {
    return (premium.servers || []).filter((srv) => {
      if (selectedProtoFilter === "all") return true;
      return (srv.protocols || []).includes(selectedProtoFilter);
    });
  }, [premium.servers, selectedProtoFilter]);

  const handleActivate = async () => {
    const urlToUse = (apiUrlInput || resolvedDefaultApiUrl || "").trim();
    if (!urlToUse) {
      showNotice("error", "Укажите адрес сервера активации (Premium API)");
      return;
    }
    if (!keyInput.trim()) {
      showNotice("error", "Введите ключ премиум-подписки");
      return;
    }
    setBusyAction("activating");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_activate", {
        apiUrl: urlToUse,
        key: keyInput.trim(),
        deviceName: null,
      });
      onPremiumUpdated(next);
      setKeyInput("");
      showNotice(
        "success",
        `Премиум-подписка «${next.plan_name || "Premium"}» активирована! Протокол добавлен в общий список туннелей.`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
    }
  };

  const handleSync = async () => {
    setBusyAction("syncing");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_sync");
      onPremiumUpdated(next);
      showNotice(
        "success",
        next.status === "active"
          ? `Подписка синхронизирована • Протоколов: ${next.safe_profiles.length}`
          : "Статус подписки обновлён"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
    }
  };

  const handleLogout = async () => {
    setBusyAction("logout");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_logout");
      onPremiumUpdated(next);
      showNotice("info", "Устройство отвязано от премиум-подписки");
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
    }
  };

  const handlePingServers = async () => {
    setBusyAction("pinging");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_ping_servers");
      onPremiumUpdated(next);
      showNotice("info", "Замер задержки до премиум-серверов завершён");
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
    }
  };

  const handleConnectPremiumProfile = async (profileId: string, label: string) => {
    if (status.connected && status.active_profile_id === profileId) {
      await onDisconnect();
      return;
    }
    setBusyAction("connecting");
    setConnectingProfileId(profileId);
    try {
      const nextStatus = await invoke<VpnStatus>("premium_connect", {
        profileId,
        mode: routing.mode || "tun",
        splitTunneling: Boolean(routing.split_tunneling),
      });
      onStatusUpdated(nextStatus);
      showNotice("success", `Подключено к премиум-серверу: ${label}`);
    } catch (err: any) {
      showNotice("error", `Ошибка подключения к премиум-серверу: ${String(err)}`);
    } finally {
      setBusyAction("idle");
      setConnectingProfileId(null);
    }
  };

  return (
    <div className="flex-1 overflow-y-auto overflow-x-hidden px-3 sm:px-5 py-3.5 space-y-4 custom-scrollbar min-h-0">
      {/* Header Hero Banner (compact vertical layout for 460px & mobile) */}
      <div
        className={`relative overflow-hidden p-3.5 rounded-2xl border space-y-3 ${
          isLightTheme
            ? isActive
              ? "bg-gradient-to-br from-amber-100/90 via-white to-emerald-50/80 border-amber-300/90 shadow-sm"
              : "bg-gradient-to-br from-amber-100/85 via-white to-amber-50/75 border-amber-300/80 shadow-sm"
            : isActive
            ? "bg-gradient-to-br from-amber-500/15 via-yellow-500/10 to-indigo-600/15 border-amber-400/40"
            : "bg-gradient-to-br from-amber-500/10 via-[#111827] to-indigo-950/30 border-amber-500/30"
        }`}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div className="w-10 h-10 rounded-xl bg-gradient-to-br from-amber-400 via-yellow-500 to-orange-500 flex items-center justify-center text-slate-950 shadow-lg shadow-amber-500/25 shrink-0">
            <Crown className="w-5 h-5" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2 flex-wrap">
              <h2 className="text-sm font-extrabold text-white tracking-tight">
                NeuroVeil Premium
              </h2>
              {isActive ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full border font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-emerald-500/15 border-emerald-500/40 text-emerald-800"
                      : "bg-emerald-500/20 border-emerald-400/40 text-emerald-300"
                  }`}
                >
                  Активен • {premium.plan_name || "Premium"}
                </span>
              ) : premium.status === "expired" ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full border font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-amber-500/20 border-amber-500/45 text-amber-800"
                      : "bg-amber-500/20 border-amber-400/40 text-amber-300"
                  }`}
                >
                  Срок истёк
                </span>
              ) : premium.status === "revoked" ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full border font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-rose-500/15 border-rose-500/40 text-rose-800"
                      : "bg-rose-500/20 border-rose-400/40 text-rose-300"
                  }`}
                >
                  Заблокирована
                </span>
              ) : (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full border font-semibold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-amber-500/20 border-amber-500/45 text-amber-900"
                      : "bg-amber-500/15 border-amber-400/30 text-amber-200"
                  }`}
                >
                  Серверы в 1 клик
                </span>
              )}
            </div>
            <p className="text-[11px] text-slate-300 mt-0.5 leading-snug">
              {isActive
                ? "Выделенные премиум-локации со скрытыми конфигами и автообновлением."
                : "Активируйте ключ подписки для доступа к быстрым серверам Veil, Obscure, Hydra v2 и VLESS."}
            </p>
          </div>
        </div>

        {isActive && (
          <div className="grid grid-cols-2 gap-1.5 text-[11px]">
            <div className="px-2.5 py-1.5 rounded-xl bg-[#0b101d]/80 border border-slate-700/70 text-slate-300 truncate">
              <span className="text-slate-400">Ключ: </span>
              <b className="font-mono text-amber-300">{premium.key_masked || "NV-PREM-••••"}</b>
            </div>
            <div className="px-2.5 py-1.5 rounded-xl bg-[#0b101d]/80 border border-slate-700/70 text-slate-300 truncate">
              <span className="text-slate-400">До: </span>
              <b className="text-emerald-300">{formatExpiryDate(premium.expires_at)}</b>{" "}
              <span className="text-slate-400 text-[10px]">({premium.days_left} д.)</span>
            </div>
            <div className="px-2.5 py-1.5 rounded-xl bg-[#0b101d]/80 border border-slate-700/70 text-slate-300 truncate">
              <span className="text-slate-400">Устройства: </span>
              <b className="text-cyan-300">
                {premium.used_devices} / {premium.max_devices || 1}
              </b>
            </div>
            <div className="px-2.5 py-1.5 rounded-xl bg-emerald-500/10 border border-emerald-500/30 text-emerald-300 flex items-center gap-1.5 truncate">
              <Lock className="w-3 h-3 shrink-0" />
              <span className="truncate font-semibold">Конфиги скрыты</span>
            </div>
          </div>
        )}

        {isActive && (
          <div className="flex items-center gap-1.5 flex-wrap">
            <button
              type="button"
              disabled={busyAction !== "idle"}
              onClick={() => void handleSync()}
              className="flex-1 py-1.5 px-2.5 rounded-xl bg-slate-800/90 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-cyan-300 flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-50 transition whitespace-nowrap"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${busyAction === "syncing" ? "animate-spin" : ""}`}
              />
              <span>Обновить</span>
            </button>
            <button
              type="button"
              disabled={busyAction !== "idle"}
              onClick={() => void handleLogout()}
              className="py-1.5 px-3 rounded-xl bg-rose-950/50 hover:bg-rose-900/60 border border-rose-500/35 text-[11px] font-semibold text-rose-300 flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-50 transition whitespace-nowrap"
              title="Отвязать это устройство от подписки"
            >
              <LogOut className="w-3.5 h-3.5" />
              <span>Выйти</span>
            </button>
          </div>
        )}

        {/* Announcement from admin */}
        {premium.announcement && (
          <div className="p-2.5 rounded-xl bg-cyan-500/10 border border-cyan-500/30 text-[11px] text-cyan-200 flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-cyan-400 shrink-0" />
            <span>{premium.announcement}</span>
          </div>
        )}
      </div>

      {/* Activation Card (when not active) */}
      {!isActive && (
        <div className="p-4 rounded-2xl bg-[#111827] border border-slate-800 space-y-3">
          <div className="flex items-center gap-2">
            <Key className="w-4 h-4 text-amber-400 shrink-0" />
            <h3 className="text-xs font-bold text-white uppercase tracking-wider">
              Активация по ключу подписки
            </h3>
          </div>
          {!resolvedDefaultApiUrl && (
            <input
              type="text"
              value={apiUrlInput}
              onChange={(e) => setApiUrlInput(e.target.value)}
              placeholder="Адрес сервера активации (http://IP:8448 или https://api.domain.com)"
              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs font-mono text-slate-200 placeholder-slate-500 focus:border-amber-400 focus:outline-none select-text"
            />
          )}
          <div className="flex flex-col sm:flex-row gap-2">
            <input
              type="text"
              value={keyInput}
              onChange={(e) => setKeyInput(e.target.value.toUpperCase())}
              onKeyDown={(e) => {
                if (e.key === "Enter" && busyAction === "idle") {
                  void handleActivate();
                }
              }}
              placeholder="NV-PREM-XXXX-XXXX-XXXX"
              className="flex-1 px-3.5 py-2.5 rounded-xl bg-[#0b101d] border border-slate-700 text-xs font-mono text-amber-200 tracking-wider placeholder-slate-500 focus:border-amber-400 focus:outline-none select-text"
            />
            <button
              type="button"
              disabled={busyAction !== "idle" || !keyInput.trim()}
              onClick={() => void handleActivate()}
              className="px-5 py-2.5 rounded-xl bg-gradient-to-r from-amber-500 via-yellow-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 disabled:opacity-45 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-lg shadow-amber-500/20 whitespace-nowrap"
            >
              {busyAction === "activating" ? (
                <RefreshCw className="w-4 h-4 animate-spin" />
              ) : (
                <Zap className="w-4 h-4" />
              )}
              <span>
                {busyAction === "activating" ? "Проверка ключа..." : "Активировать ключ"}
              </span>
            </button>
          </div>
          <p className="text-[10.5px] text-slate-400">
            После активации это устройство привяжется к подписке, а ваш премиум-протокол автоматически появится в общем списке туннелей с золотым уголком.
          </p>
        </div>
      )}

      {/* Active Premium Locations List */}
      {isActive && (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 flex-wrap">
              <h3 className="text-xs font-bold uppercase tracking-wider text-amber-300 flex items-center gap-1.5">
                <Globe className="w-3.5 h-3.5" />
                <span>Премиум-локации ({filteredServers.length})</span>
              </h3>
              {availableProtocols.length > 1 && (
                <div className="flex items-center gap-1 flex-wrap">
                  <button
                    type="button"
                    onClick={() => setSelectedProtoFilter("all")}
                    className={`px-2 py-0.5 rounded-lg border text-[10px] font-semibold cursor-pointer transition ${
                      selectedProtoFilter === "all"
                        ? "bg-amber-500/20 border-amber-400/50 text-amber-200"
                        : "bg-[#0d1322] border-slate-800 text-slate-400 hover:text-white"
                    }`}
                  >
                    Все
                  </button>
                  {availableProtocols.map((proto) => (
                    <button
                      key={proto}
                      type="button"
                      onClick={() => setSelectedProtoFilter(proto)}
                      className={`px-2 py-0.5 rounded-lg border text-[10px] font-semibold cursor-pointer transition ${
                        selectedProtoFilter === proto
                          ? "bg-cyan-500/20 border-cyan-400/50 text-cyan-200"
                          : "bg-[#0d1322] border-slate-800 text-slate-400 hover:text-white"
                      }`}
                    >
                      {getCompactProtocolName(proto)}
                    </button>
                  ))}
                </div>
              )}
            </div>

            <button
              type="button"
              disabled={busyAction !== "idle" || (premium.servers || []).length === 0}
              onClick={() => void handlePingServers()}
              className="px-2.5 py-1 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer disabled:opacity-45 transition"
            >
              <Activity
                className={`w-3.5 h-3.5 ${busyAction === "pinging" ? "animate-pulse" : ""}`}
              />
              <span>{busyAction === "pinging" ? "Замер..." : "Замерить пинг"}</span>
            </button>
          </div>

          {filteredServers.length === 0 ? (
            <div className="p-6 rounded-2xl bg-[#111827] border border-slate-800 text-center space-y-2">
              <Server className="w-7 h-7 text-slate-500 mx-auto" />
              <div className="text-xs font-bold text-white">Локации пока не добавлены</div>
              <p className="text-[11px] text-slate-400">
                Администратор ещё не опубликовал премиум-серверы или выберите другой фильтр протокола.
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
              {filteredServers.map((srv) => {
                const srvProfiles = (premium.safe_profiles || []).filter(
                  (p) =>
                    p.server_id === srv.id &&
                    (selectedProtoFilter === "all" || p.protocol === selectedProtoFilter)
                );
                const chosenProtoId =
                  selectedServerProtoMap[srv.id] &&
                  srvProfiles.some((p) => p.id === selectedServerProtoMap[srv.id])
                    ? selectedServerProtoMap[srv.id]
                    : srvProfiles[0]?.id || "";
                const chosenProf = srvProfiles.find((p) => p.id === chosenProtoId) || srvProfiles[0];
                const isConnectedHere =
                  status.connected &&
                  Boolean(status.active_profile_id) &&
                  srvProfiles.some((p) => p.id === status.active_profile_id);
                const isThisConnecting =
                  busyAction === "connecting" &&
                  Boolean(connectingProfileId) &&
                  srvProfiles.some((p) => p.id === connectingProfileId);

                const pingColor =
                  srv.ping_ms == null
                    ? "text-slate-400"
                    : srv.ping_ms <= 75
                    ? "text-emerald-400"
                    : srv.ping_ms <= 160
                    ? "text-amber-300"
                    : "text-rose-400";

                return (
                  <div
                    key={srv.id}
                    className={`p-3.5 rounded-2xl border transition space-y-2.5 ${
                      isConnectedHere
                        ? "bg-emerald-950/25 border-emerald-400/55 shadow-lg shadow-emerald-500/10"
                        : "bg-[#111827] border-slate-800 hover:border-slate-700"
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex items-center gap-2.5 min-w-0">
                        <span className="text-2xl leading-none shrink-0" aria-hidden="true">
                          {countryCodeToFlag(srv.country_code)}
                        </span>
                        <div className="min-w-0">
                          <div className="text-xs font-bold text-white flex items-center gap-1.5 flex-wrap">
                            <span className="truncate">{srv.country_name || srv.name}</span>
                            {srv.city && (
                              <span className="text-[10.5px] font-normal text-slate-400 truncate">
                                • {srv.city}
                              </span>
                            )}
                          </div>
                          <div className="text-[10.5px] text-slate-400 flex items-center gap-2 mt-0.5">
                            <span className="inline-flex items-center gap-1">
                              <span
                                className={`w-1.5 h-1.5 rounded-full ${
                                  srv.online ? "bg-emerald-400" : "bg-rose-400"
                                }`}
                              />
                              {srv.online ? "Онлайн" : "Обслуживание"}
                            </span>
                            {srv.load_percent > 0 && (
                              <span>Нагрузка: {srv.load_percent}%</span>
                            )}
                            <span className={`font-mono font-semibold ${pingColor}`}>
                              {srv.ping_ms != null ? `${srv.ping_ms} мс` : "—"}
                            </span>
                          </div>
                        </div>
                      </div>

                      <button
                        type="button"
                        disabled={!chosenProf || !srv.online || busyAction !== "idle"}
                        onClick={() =>
                          chosenProf &&
                          void handleConnectPremiumProfile(
                            chosenProf.id,
                            `${srv.country_name || srv.name} (${getCompactProtocolName(chosenProf.protocol)})`
                          )
                        }
                        className={`px-3 py-1.5 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-40 transition shrink-0 ${
                          isConnectedHere
                            ? "bg-rose-500/20 hover:bg-rose-500/30 border border-rose-400/50 text-rose-200"
                            : "bg-gradient-to-r from-amber-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 text-slate-950 shadow-sm shadow-amber-500/20"
                        }`}
                      >
                        {isThisConnecting ? (
                          <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                        ) : (
                          <Power className="w-3.5 h-3.5" />
                        )}
                        <span>
                          {isThisConnecting
                            ? "Вход..."
                            : isConnectedHere
                            ? "Отключить"
                            : "Подключить"}
                        </span>
                      </button>
                    </div>

                    {/* Protocol selector pills for this server */}
                    {srvProfiles.length > 0 && (
                      <div className="flex items-center gap-1.5 flex-wrap pt-0.5">
                        {srvProfiles.map((prof) => {
                          const meta = getProtocolMeta(prof.protocol);
                          const isPicked = chosenProf?.id === prof.id;
                          return (
                            <button
                              key={prof.id}
                              type="button"
                              onClick={() =>
                                setSelectedServerProtoMap((prev) => ({
                                  ...prev,
                                  [srv.id]: prof.id,
                                }))
                              }
                              style={
                                isPicked
                                  ? getProtocolBadgeStyle(meta, isLightTheme)
                                  : undefined
                              }
                              className={`px-2 py-0.5 rounded-md border text-[10px] font-mono font-bold transition cursor-pointer ${
                                isPicked
                                  ? "ring-1 ring-amber-400/50"
                                  : "bg-[#0b101d] border-slate-800 text-slate-400 hover:text-slate-200"
                              }`}
                            >
                              {getCompactProtocolName(prof.protocol)}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Single Purchase Card -> Opens Modal Configurator (Tariff, Protocol, Location) */}
      <div className="pt-1">
        <div className="p-4 rounded-2xl bg-gradient-to-br from-amber-500/12 via-[#111827] to-[#0b101d] border border-amber-400/40 shadow-lg shadow-amber-500/10 space-y-3">
          <div className="flex items-start justify-between gap-2.5">
            <div className="space-y-1 min-w-0">
              <div className="flex items-center gap-1.5">
                <ShieldCheck className="w-4 h-4 text-amber-400 shrink-0" />
                <h3 className="text-xs font-extrabold uppercase tracking-wider text-white">
                  {isActive ? "Оформить или продлить подписку" : "Подписка NeuroVeil Premium"}
                </h3>
              </div>
              <p className="text-[11px] text-slate-300 leading-snug">
                Выберите подходящий тариф, нужный протокол обхода и локацию из доступных серверов.
              </p>
            </div>
          </div>

          <ul className="space-y-1.5 text-[11px] text-slate-300">
            <li className="flex items-start gap-1.5">
              <Check className="w-3.5 h-3.5 text-emerald-400 shrink-0 mt-0.5" />
              <span>Выбор локации и протокола (Veil, Obscure, Hydra v2, VLESS и др.)</span>
            </li>
            <li className="flex items-start gap-1.5">
              <Check className="w-3.5 h-3.5 text-emerald-400 shrink-0 mt-0.5" />
              <span>Автоматическое добавление в общий список и раздельное туннелирование</span>
            </li>
          </ul>

          <div className="space-y-1.5">
            <button
              type="button"
              disabled
              onClick={handleOpenBuyModal}
              className="w-full py-2.5 px-4 rounded-xl bg-slate-800/80 border border-slate-700/80 text-xs font-extrabold text-slate-400 flex items-center justify-center gap-1.5 cursor-not-allowed opacity-60"
            >
              <Crown className="w-4 h-4 text-slate-500" />
              <span>Купить подписку</span>
            </button>
            <div className="text-center text-[11px] font-medium text-amber-300/85">
              Функция в разработке
            </div>
          </div>
        </div>
      </div>

      {/* Buy Subscription Selection Modal (Tariff + Protocol + Location) */}
      {showBuyModal && (
        <div
          className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-3"
          onClick={() => setShowBuyModal(false)}
        >
          <div
            className="w-full max-w-md max-h-[88vh] rounded-2xl bg-[#0d1322] border border-amber-400/40 shadow-2xl flex flex-col overflow-hidden"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="px-4 py-3 border-b border-slate-800 bg-[#111827] flex items-center justify-between gap-2 shrink-0">
              <div className="flex items-center gap-2 min-w-0">
                <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-amber-400 to-orange-500 flex items-center justify-center text-slate-950 shrink-0">
                  <Crown className="w-4 h-4" />
                </div>
                <div className="min-w-0">
                  <div className="text-xs font-extrabold text-white truncate">
                    Настройка подписки Premium
                  </div>
                  <div className="text-[10px] text-slate-400 truncate">
                    Выберите тариф, локацию и протокол
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setShowBuyModal(false)}
                className="p-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-4 space-y-4 custom-scrollbar min-h-0">
              {/* 1. Tariff selection */}
              <div className="space-y-1.5">
                <label className="block text-[11px] font-bold uppercase tracking-wider text-amber-300">
                  1. Тариф
                </label>
                <div className="space-y-1.5">
                  {PREMIUM_PLANS.map((plan) => {
                    const selected = activeBuyPlan?.id === plan.id;
                    return (
                      <button
                        key={plan.id}
                        type="button"
                        onClick={() => {
                          setBuyPlanId(plan.id);
                        }}
                        className={`w-full p-2.5 rounded-xl border text-left transition flex items-center justify-between gap-2 cursor-pointer ${
                          selected
                            ? "bg-amber-500/15 border-amber-400/60 shadow-sm"
                            : "bg-[#0b101d] border-slate-800 hover:border-slate-700"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5 flex-wrap">
                            <span className="text-xs font-bold text-white">{plan.name}</span>
                            {plan.badge && (
                              <span className="text-[9px] px-1.5 py-0.5 rounded-full bg-amber-500/25 border border-amber-400/50 text-amber-200 font-bold">
                                {plan.badge}
                              </span>
                            )}
                          </div>
                          <div className="text-[10px] text-slate-400 mt-0.5">{plan.period}</div>
                        </div>
                        <div className="text-sm font-extrabold text-amber-300 shrink-0">
                          {plan.price}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* 2. Location selection (live from Premium API via X-Client-Token) */}
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <label className="block text-[11px] font-bold uppercase tracking-wider text-cyan-300">
                    2. Локация из доступных ({buyLocations.length})
                  </label>
                  <button
                    type="button"
                    disabled={catalogLoading}
                    onClick={() => void fetchLiveCatalog()}
                    className="text-[10px] px-2 py-0.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-cyan-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                  >
                    <RefreshCw className={`w-3 h-3 ${catalogLoading ? "animate-spin" : ""}`} />
                    <span>Обновить</span>
                  </button>
                </div>

                {catalogLoading && buyLocations.length === 0 ? (
                  <div className="p-4 rounded-xl bg-[#0b101d] border border-slate-800 text-center text-[11px] text-slate-400 flex items-center justify-center gap-2">
                    <RefreshCw className="w-3.5 h-3.5 animate-spin text-cyan-400" />
                    <span>Синхронизация доступных серверов...</span>
                  </div>
                ) : catalogError && buyLocations.length === 0 ? (
                  <div className="p-3 rounded-xl bg-rose-950/35 border border-rose-500/35 text-[11px] text-rose-200 space-y-2">
                    <div>{catalogError}</div>
                    {!resolvedDefaultApiUrl && (
                      <div className="flex gap-1.5">
                        <input
                          type="text"
                          value={apiUrlInput}
                          onChange={(e) => setApiUrlInput(e.target.value)}
                          placeholder="http://IP:8448 или https://api.domain.com"
                          className="flex-1 min-w-0 px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700 text-[11px] font-mono text-white select-text"
                        />
                        <button
                          type="button"
                          onClick={() => void fetchLiveCatalog(apiUrlInput)}
                          className="px-2.5 py-1 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-[11px] font-bold text-white cursor-pointer shrink-0"
                        >
                          Загрузить
                        </button>
                      </div>
                    )}
                  </div>
                ) : buyLocations.length === 0 ? (
                  <div className="p-4 rounded-xl bg-[#0b101d] border border-slate-800 text-center text-[11px] text-slate-400">
                    Доступные премиум-серверы пока не добавлены администратором.
                  </div>
                ) : (
                  <div className="grid grid-cols-1 gap-1.5">
                    {buyLocations.map((loc) => {
                      const selected = activeBuyLocation?.id === loc.id;
                      return (
                        <button
                          key={loc.id}
                          type="button"
                          onClick={() => {
                            setBuyLocationId(loc.id);
                            if (
                              !loc.protocols.some(
                                (p) => p.toLowerCase() === buyProtocol.toLowerCase()
                              )
                            ) {
                              setBuyProtocol((loc.protocols[0] || "").toLowerCase());
                            }
                          }}
                          className={`w-full p-2.5 rounded-xl border text-left transition flex items-center justify-between gap-2 cursor-pointer ${
                            selected
                              ? "bg-cyan-500/15 border-cyan-400/60"
                              : "bg-[#0b101d] border-slate-800 hover:border-slate-700"
                          }`}
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <span className="text-lg leading-none shrink-0">
                              {countryCodeToFlag(loc.country_code)}
                            </span>
                            <div className="min-w-0">
                              <div className="text-xs font-bold text-white truncate flex items-center gap-1.5">
                                <span className="truncate">{loc.name}</span>
                                <span
                                  className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                    loc.online ? "bg-emerald-400" : "bg-rose-400"
                                  }`}
                                />
                              </div>
                              <div className="text-[10px] text-slate-400 truncate">
                                {loc.city ? `${loc.city} • ` : ""}
                                {loc.online ? `Онлайн (${loc.load_percent}%)` : "Обслуживание"}
                              </div>
                            </div>
                          </div>
                          <span
                            className={`w-3.5 h-3.5 rounded-full border flex items-center justify-center shrink-0 ${
                              selected
                                ? "border-cyan-400 bg-cyan-500"
                                : "border-slate-600 bg-transparent"
                            }`}
                          >
                            {selected && <span className="w-1.5 h-1.5 rounded-full bg-white" />}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* 3. Protocol selection (colored deploy-style cards with full description) */}
              <div className="space-y-1.5">
                <label className="block text-[11px] font-bold uppercase tracking-wider text-emerald-300">
                  3. Протокол
                </label>
                {availableBuyProtocols.length === 0 ? (
                  <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 text-[11px] text-slate-400">
                    Выберите доступную локацию, чтобы увидеть установленные на ней протоколы.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {availableBuyProtocols.map((proto) => {
                      const norm = proto.toLowerCase();
                      const selected =
                        (buyProtocol || availableBuyProtocols[0] || "").toLowerCase() === norm;
                      const meta = getProtocolMeta(norm);
                      return (
                        <button
                          key={norm}
                          type="button"
                          onClick={() => setBuyProtocol(norm)}
                          style={{
                            background: selected
                              ? meta.bg
                              : "var(--bg-card-alt, #0b101d)",
                            borderColor: selected
                              ? meta.accent
                              : "var(--border-card, rgba(51, 65, 85, 0.55))",
                            boxShadow: selected ? `0 0 12px ${meta.accent}33` : undefined,
                          }}
                          className="relative overflow-hidden w-full text-left flex items-start gap-2.5 p-2.5 pl-3.5 rounded-xl border cursor-pointer transition hover:brightness-110"
                        >
                          <span
                            style={{
                              background: meta.isHybrid ? meta.gradientLine : meta.accent,
                            }}
                            className="absolute left-0 top-0 bottom-0 w-1"
                          />
                          <div className="min-w-0 flex-1 space-y-1">
                            <div className="flex items-center justify-between gap-1.5 flex-wrap">
                              <span className="text-xs font-bold text-white flex items-center gap-1.5 min-w-0">
                                <span
                                  style={{
                                    background: meta.isHybrid ? meta.gradientLine : meta.accent,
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
                            <p className="protocol-card-desc text-[10.5px] leading-snug text-slate-300">
                              {meta.description}
                            </p>
                          </div>
                          <span
                            style={
                              selected
                                ? { borderColor: meta.accent, backgroundColor: meta.accent }
                                : undefined
                            }
                            className={`w-3.5 h-3.5 mt-0.5 rounded-full border flex items-center justify-center shrink-0 ${
                              selected ? "" : "border-slate-600 bg-transparent"
                            }`}
                          >
                            {selected && <span className="w-1.5 h-1.5 rounded-full bg-white" />}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Order Summary */}
              {activeBuyLocation && (
                <div className="p-3 rounded-xl bg-[#0b101d] border border-slate-800 space-y-1 text-[11px]">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-slate-400">Тариф:</span>
                    <span className="font-bold text-white">
                      {activeBuyPlan?.name} ({activeBuyPlan?.price})
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-slate-400">Локация:</span>
                    <span className="font-semibold text-cyan-200">
                      {countryCodeToFlag(activeBuyLocation.country_code)}{" "}
                      {activeBuyLocation.name}
                      {activeBuyLocation.city ? ` • ${activeBuyLocation.city}` : ""}
                    </span>
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-slate-400">Протокол:</span>
                    <span className="font-mono font-bold text-emerald-300">
                      {getProtocolMeta(buyProtocol || availableBuyProtocols[0] || "").label}
                    </span>
                  </div>
                </div>
              )}
            </div>

            <div className="p-3 border-t border-slate-800 bg-[#111827] flex items-center gap-2 shrink-0">
              <button
                type="button"
                disabled={buyBusy}
                onClick={() => setShowBuyModal(false)}
                className="px-3.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 disabled:opacity-45 text-xs font-semibold text-slate-300 cursor-pointer"
              >
                Закрыть
              </button>
              <button
                type="button"
                disabled={buyBusy || !activeBuyLocation || availableBuyProtocols.length === 0}
                onClick={() => void handleConfirmBuyOrder()}
                className="flex-1 py-2 px-4 rounded-xl bg-gradient-to-r from-amber-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 disabled:opacity-45 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer"
              >
                {buyBusy ? (
                  <RefreshCw className="w-4 h-4 animate-spin" />
                ) : (
                  <Check className="w-4 h-4" />
                )}
                <span>{buyBusy ? "Создание и активация..." : "Подтвердить выбор"}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
