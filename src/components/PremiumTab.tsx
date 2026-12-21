import React, { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  Check,
  CreditCard,
  Crown,
  Globe,
  Key,
  Lock,
  LogOut,
  Plus,
  Power,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  Zap,
} from "lucide-react";
import {
  PremiumPlan,
  PremiumServerPublic,
  PremiumSubscriptionEntry,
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

export type PremiumDeviceTier = 1 | 3 | 5 | 7;

export const PREMIUM_DEVICE_TIERS: Array<{
  devices: PremiumDeviceTier;
  monthlyRub: number;
}> = [
  { devices: 1, monthlyRub: 100 },
  { devices: 3, monthlyRub: 150 },
  { devices: 5, monthlyRub: 200 },
  { devices: 7, monthlyRub: 250 },
];

const PREMIUM_PERIOD_PRESETS: Array<{
  id: string;
  name: string;
  months: number;
  duration_days: number;
  discountPct: number;
  badge: string;
}> = [
  { id: "plan_1m", name: "1 месяц", months: 1, duration_days: 30, discountPct: 0, badge: "" },
  {
    id: "plan_3m",
    name: "3 месяца",
    months: 3,
    duration_days: 90,
    discountPct: 10,
    badge: "Популярный • -10%",
  },
  {
    id: "plan_6m",
    name: "6 месяцев",
    months: 6,
    duration_days: 180,
    discountPct: 20,
    badge: "Выгодно -20%",
  },
];

export function formatDevicesLabel(count: number): string {
  if (count === 1) return "1 устройство";
  if (count >= 2 && count <= 4) return `${count} устройства`;
  return `${count} устройств`;
}

function formatRubPrice(amount: number): string {
  return `${Math.round(amount).toLocaleString("ru-RU").replace(/\u00a0/g, " ")} ₽`;
}

export interface ComputedPremiumPlan extends PremiumPlan {
  priceRub: number;
  fullPriceRub: number;
  fullPrice: string;
  discountPct: number;
}

export function buildPremiumPlansForDevices(devices: PremiumDeviceTier): ComputedPremiumPlan[] {
  const tier =
    PREMIUM_DEVICE_TIERS.find((t) => t.devices === devices) || PREMIUM_DEVICE_TIERS[0];
  const devLabel = formatDevicesLabel(tier.devices);
  return PREMIUM_PERIOD_PRESETS.map((p) => {
    const fullPriceRub = tier.monthlyRub * p.months;
    const priceRub = Math.round(fullPriceRub * (1 - p.discountPct / 100));
    return {
      id: `plan_${tier.devices}d_${p.id.replace(/^plan_/, "")}`,
      name: p.name,
      price: formatRubPrice(priceRub),
      old_price: p.discountPct > 0 ? formatRubPrice(fullPriceRub) : "",
      discount_pct: p.discountPct,
      priceRub,
      fullPriceRub,
      fullPrice: formatRubPrice(fullPriceRub),
      discountPct: p.discountPct,
      period: `${p.duration_days} дней • ${devLabel}`,
      duration_days: p.duration_days,
      max_devices: tier.devices,
      badge: p.badge,
      features: [
        `Тариф на ${devLabel}`,
        "Протокол Veil Hybrid (QUIC / H3)",
        "Высокая скорость без лимита трафика",
      ],
    };
  });
}

export function buildAllDefaultPremiumPlans(): PremiumPlan[] {
  return PREMIUM_DEVICE_TIERS.flatMap((tier) => buildPremiumPlansForDevices(tier.devices));
}

function parsePriceAmount(raw?: string): number | null {
  if (!raw) return null;
  const digits = raw.replace(/[^\d]/g, "");
  if (!digits) return null;
  const n = Number(digits);
  return Number.isFinite(n) && n > 0 ? n : null;
}

function formatDeviceListRu(counts: number[]): string {
  if (counts.length === 0) return "1 устройство";
  if (counts.length === 1) return formatDevicesLabel(counts[0]);
  const last = counts[counts.length - 1];
  const head = counts.slice(0, -1).join(", ");
  return `${head} или ${formatDevicesLabel(last)}`;
}

export const PREMIUM_PLANS: PremiumPlan[] = buildAllDefaultPremiumPlans();

interface PremiumTabProps {
  premium: PremiumSubscriptionState;
  status: VpnStatus;
  routing: RoutingConfig;
  isLightTheme: boolean;
  onPremiumUpdated: (next: PremiumSubscriptionState) => void;
  onStatusUpdated: (next: VpnStatus) => void;
  onDisconnect: () => Promise<void>;
  onOpenBuyModal: () => void;
  showNotice: (type: "success" | "error" | "info", text: string) => void;
}

interface PremiumBuyPopupProps {
  premium: PremiumSubscriptionState;
  isLightTheme: boolean;
  onPremiumUpdated: (next: PremiumSubscriptionState) => void;
  onClose: () => void;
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
    case "hysteria2":
      return "Hysteria 2";
    case "wireguard":
      return "WireGuard";
    default:
      return getProtocolMeta(proto).label;
  }
}

function isVeilProtocolName(proto: string): boolean {
  const p = (proto || "").trim().toLowerCase();
  return p === "veil" || p === "veil_quic" || p === "veil_hybrid";
}

export const PremiumBuyPopup: React.FC<PremiumBuyPopupProps> = ({
  premium,
  isLightTheme,
  onPremiumUpdated,
  onClose,
  showNotice,
}) => {
  const resolvedDefaultApiUrl = (DEFAULT_PREMIUM_API_URL || premium.api_url || "").trim();
  const [apiUrlInput, setApiUrlInput] = useState(resolvedDefaultApiUrl);
  const [buyDevices, setBuyDevices] = useState<number>(1);
  const [buyPlanId, setBuyPlanId] = useState<string>("");
  const [buyLocationId, setBuyLocationId] = useState<string>("");
  const [buyBusy, setBuyBusy] = useState(false);
  const [catalogServers, setCatalogServers] = useState<PremiumServerPublic[]>([]);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);

  const syncedPlans: PremiumPlan[] = useMemo(() => {
    if (premium.plans && premium.plans.length > 0) {
      return premium.plans;
    }
    return PREMIUM_PLANS;
  }, [premium.plans]);

  const deviceTiers = useMemo(() => {
    const map = new Map<number, PremiumPlan[]>();
    for (const p of syncedPlans) {
      const dev = Math.max(1, Number(p.max_devices) || 1);
      const bucket = map.get(dev);
      if (bucket) bucket.push(p);
      else map.set(dev, [p]);
    }
    return Array.from(map.entries())
      .sort((a, b) => a[0] - b[0])
      .map(([devices, plans]) => {
        const monthly = plans.find((p) => p.duration_days >= 28 && p.duration_days <= 31);
        let hint = "";
        if (monthly) {
          const num = parsePriceAmount(monthly.price);
          hint = num ? `${formatRubPrice(num)}/м` : monthly.price;
        } else {
          const sorted = [...plans].sort(
            (a, b) => (a.duration_days || 30) - (b.duration_days || 30)
          );
          const first = sorted[0];
          const num = parsePriceAmount(first?.price);
          if (num && first?.duration_days) {
            const perMonth = Math.round(num / Math.max(1, first.duration_days / 30));
            hint = `${formatRubPrice(perMonth)}/м`;
          } else {
            hint = first?.price || "";
          }
        }
        return { devices, plans, hint };
      });
  }, [syncedPlans]);

  const activeDevices = useMemo(() => {
    if (deviceTiers.some((t) => t.devices === buyDevices)) return buyDevices;
    return deviceTiers[0]?.devices || 1;
  }, [deviceTiers, buyDevices]);

  const visiblePlans = useMemo(() => {
    const tier = deviceTiers.find((t) => t.devices === activeDevices);
    return tier ? tier.plans : syncedPlans;
  }, [deviceTiers, activeDevices, syncedPlans]);

  useEffect(() => {
    if (resolvedDefaultApiUrl && !apiUrlInput) {
      setApiUrlInput(resolvedDefaultApiUrl);
    }
  }, [resolvedDefaultApiUrl, apiUrlInput]);

  const fetchLiveCatalog = async (overrideUrl?: string) => {
    const urlToUse = (overrideUrl ?? apiUrlInput ?? resolvedDefaultApiUrl ?? "").trim();
    if (!urlToUse) {
      setCatalogServers([]);
      setCatalogError("Не указан адрес Premium API. Введите адрес сервера для синхронизации локаций и тарифов.");
      return;
    }
    setCatalogLoading(true);
    setCatalogError(null);
    try {
      const liveServers = await invoke<PremiumServerPublic[]>("premium_fetch_catalog", {
        apiUrl: urlToUse,
      });
      try {
        const freshPrem = await invoke<PremiumSubscriptionState>("premium_get_state");
        onPremiumUpdated(freshPrem);
      } catch {
        // ignore if secondary read fails; state-updated event also propagates
      }
      const list = (liveServers || []).filter(
        (s) =>
          !s.protocols ||
          s.protocols.length === 0 ||
          s.protocols.some((p) => isVeilProtocolName(p))
      );
      setCatalogServers(list);
      if (list.length > 0) {
        setBuyLocationId((prev) => {
          const valid = list.find((s) => s.id === prev);
          return (valid || list[0]).id;
        });
      } else {
        setBuyLocationId("");
      }
    } catch (err: any) {
      setCatalogError(String(err));
    } finally {
      setCatalogLoading(false);
    }
  };

  useEffect(() => {
    void fetchLiveCatalog(resolvedDefaultApiUrl || undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [resolvedDefaultApiUrl]);

  const buyLocations: BuyLocationOption[] = useMemo(() => {
    const fallback = (premium.servers || []).filter(
      (s) =>
        !s.protocols ||
        s.protocols.length === 0 ||
        s.protocols.some((p) => isVeilProtocolName(p))
    );
    const source = catalogServers.length > 0 ? catalogServers : fallback;
    return source.map((s) => ({
      id: s.id,
      name: s.country_name || s.name,
      country_code: s.country_code,
      city: s.city,
      online: s.online,
      load_percent: s.load_percent,
      protocols: s.protocols || ["veil"],
    }));
  }, [catalogServers, premium.servers]);

  const activeBuyLocation = useMemo(
    () => buyLocations.find((l) => l.id === buyLocationId) || buyLocations[0] || null,
    [buyLocations, buyLocationId]
  );

  const activeBuyPlan = useMemo(
    () => visiblePlans.find((p) => p.id === buyPlanId) || visiblePlans[0] || null,
    [visiblePlans, buyPlanId]
  );

  const handleProceedToPayment = async () => {
    if (!activeBuyLocation || !activeBuyPlan) {
      showNotice("error", "Выберите тариф и локацию");
      return;
    }
    const urlToUse = (apiUrlInput || resolvedDefaultApiUrl || "").trim();
    if (!urlToUse) {
      showNotice("error", "Не указан адрес сервера Premium API");
      return;
    }
    const planDevices = Math.max(1, Number(activeBuyPlan.max_devices) || activeDevices || 1);
    setBuyBusy(true);
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_order_and_activate", {
        apiUrl: urlToUse,
        planName: `${activeBuyPlan.name} (${formatDevicesLabel(planDevices)})`,
        durationDays: activeBuyPlan.duration_days || 30,
        maxDevices: planDevices,
        serverId: activeBuyLocation.id,
        protocol: "veil",
      });
      onPremiumUpdated(next);
      showNotice(
        "success",
        `Подписка «${activeBuyPlan.name}» (${formatDevicesLabel(planDevices)} • Veil • ${activeBuyLocation.name}) активирована!`
      );
      onClose();
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBuyBusy(false);
    }
  };

  const switcherGridCols =
    deviceTiers.length <= 2
      ? "grid-cols-2"
      : deviceTiers.length === 3
      ? "grid-cols-3"
      : "grid-cols-4";

  return (
    <div className="flex-1 flex flex-col overflow-hidden min-h-0 w-full">
      <div className="flex-1 overflow-y-auto px-4 pb-4 pt-1 space-y-4 custom-scrollbar min-h-0">
        {/* Intro Strip */}
        <div className="flex items-center gap-3 p-3 rounded-2xl nv-vps-card">
          <div className="w-9 h-9 rounded-xl bg-gradient-to-br from-amber-400 via-yellow-500 to-orange-500 flex items-center justify-center text-slate-950 shadow-md shadow-amber-500/20 shrink-0">
            <Crown className="w-4.5 h-4.5" />
          </div>
          <div className="min-w-0">
            <div className="text-[13px] font-extrabold text-white leading-tight">
              Подписка NeuroVeil Premium
            </div>
            <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
              Выберите количество устройств и срок • Протокол{" "}
              <b className="text-emerald-300">Veil Hybrid</b>
            </div>
          </div>
        </div>

        {/* 1. Tariff selection + Dynamic Device Tier Switcher */}
        <div className="space-y-2.5">
          <div className="flex items-center justify-between gap-2">
            <label className="text-[11px] font-bold uppercase tracking-wider text-amber-300">
              1. Тариф и количество устройств
            </label>
            <span
              className={`text-[10px] px-2 py-0.5 rounded-full font-semibold ${
                isLightTheme
                  ? "bg-amber-500/18 text-amber-900"
                  : "bg-amber-500/15 text-amber-200"
              }`}
            >
              {formatDevicesLabel(activeDevices)}
            </span>
          </div>

          {/* Segmented Device Tier Switcher (derived dynamically from synced API plans) */}
          {deviceTiers.length > 1 && (
            <div className={`grid ${switcherGridCols} gap-1.5 p-1 rounded-xl nv-stats-strip`}>
              {deviceTiers.map((tier) => {
                const active = activeDevices === tier.devices;
                return (
                  <button
                    key={tier.devices}
                    type="button"
                    onClick={() => setBuyDevices(tier.devices)}
                    className={`py-1.5 px-2 rounded-lg text-center transition cursor-pointer border ${
                      active
                        ? isLightTheme
                          ? "bg-amber-500/20 border-amber-500/70 text-amber-950 shadow-sm"
                          : "bg-amber-500/20 border-amber-400/65 text-white shadow-sm"
                        : "border-transparent text-slate-400 hover:text-white hover:bg-white/[0.04]"
                    }`}
                  >
                    <div className="text-xs font-extrabold leading-tight">
                      {tier.devices}{" "}
                      <span className="text-[10px] font-semibold opacity-80">устр.</span>
                    </div>
                    {tier.hint && (
                      <div
                        className={`text-[9.5px] font-mono mt-0.5 truncate ${
                          active ? "text-amber-300 font-bold" : "text-slate-500"
                        }`}
                      >
                        {tier.hint}
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          )}

          <div className="space-y-1.5">
            {visiblePlans.map((plan) => {
              const selected = activeBuyPlan?.id === plan.id;
              const periodLabel =
                (plan.period || "").trim() ||
                `${plan.duration_days || 30} дней • ${formatDevicesLabel(
                  Math.max(1, plan.max_devices || activeDevices)
                )}`;
              return (
                <button
                  key={plan.id}
                  type="button"
                  onClick={() => setBuyPlanId(plan.id)}
                  className={`w-full p-2.5 px-3 rounded-xl border text-left transition flex items-center justify-between gap-2 cursor-pointer ${
                    selected
                      ? isLightTheme
                        ? "bg-amber-500/16 border-amber-500/70 shadow-sm"
                        : "bg-amber-500/15 border-amber-400/65 shadow-sm"
                      : "nv-key-row border-transparent"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span className="text-xs font-bold text-white">{plan.name}</span>
                      {plan.badge && (
                        <span
                          className={`text-[9.5px] px-1.5 py-0.5 rounded-full font-bold ${
                            isLightTheme
                              ? "bg-amber-500/22 text-amber-900 border border-amber-500/45"
                              : "bg-amber-500/22 text-amber-200 border border-amber-400/45"
                          }`}
                        >
                          {plan.badge}
                        </span>
                      )}
                    </div>
                    <div className="text-[10.5px] text-slate-400 mt-0.5">{periodLabel}</div>
                  </div>
                  <div className="text-right shrink-0 tabular-nums">
                    {plan.old_price && (
                      <div className="text-[10px] text-slate-500 line-through leading-none mb-0.5">
                        {plan.old_price}
                      </div>
                    )}
                    <div className="text-sm font-extrabold text-amber-300 leading-tight">
                      {plan.price}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* 2. Location selection (live from Premium API, Veil-enabled) */}
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <label className="text-[11px] font-bold uppercase tracking-wider text-cyan-300">
              2. Локация ({buyLocations.length})
            </label>
            <button
              type="button"
              disabled={catalogLoading}
              onClick={() => void fetchLiveCatalog()}
              className="text-[10.5px] px-2.5 py-1 rounded-lg nv-tonal-btn text-cyan-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
            >
              <RefreshCw className={`w-3 h-3 ${catalogLoading ? "animate-spin" : ""}`} />
              <span>Обновить</span>
            </button>
          </div>

          {catalogLoading && buyLocations.length === 0 ? (
            <div className="p-4 rounded-xl nv-stats-strip text-center text-[11px] text-slate-400 flex items-center justify-center gap-2">
              <RefreshCw className="w-3.5 h-3.5 animate-spin text-cyan-400" />
              <span>Синхронизация доступных серверов...</span>
            </div>
          ) : catalogError && buyLocations.length === 0 ? (
            <div className="p-3 rounded-xl bg-rose-500/12 border border-rose-500/35 text-[11px] text-rose-200 space-y-2">
              <div>{catalogError}</div>
              {!resolvedDefaultApiUrl && (
                <div className="flex gap-1.5">
                  <input
                    type="text"
                    value={apiUrlInput}
                    onChange={(e) => setApiUrlInput(e.target.value)}
                    placeholder="http://IP:8448 или https://api.domain.com"
                    className="flex-1 min-w-0 px-2.5 py-1.5 rounded-lg nv-stats-strip border border-transparent focus:border-cyan-500/60 text-[11px] font-mono text-white select-text focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void fetchLiveCatalog(apiUrlInput)}
                    className="px-3 py-1.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-[11px] font-bold text-white cursor-pointer shrink-0 keep-white"
                  >
                    Загрузить
                  </button>
                </div>
              )}
            </div>
          ) : buyLocations.length === 0 ? (
            <div className="p-4 rounded-xl nv-stats-strip text-center text-[11px] text-slate-400">
              Доступные серверы с протоколом Veil пока не добавлены.
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-1.5">
              {buyLocations.map((loc) => {
                const selected = activeBuyLocation?.id === loc.id;
                return (
                  <button
                    key={loc.id}
                    type="button"
                    onClick={() => setBuyLocationId(loc.id)}
                    className={`w-full p-2.5 px-3 rounded-xl border text-left transition flex items-center justify-between gap-2 cursor-pointer ${
                      selected
                        ? isLightTheme
                          ? "bg-cyan-500/14 border-cyan-500/70"
                          : "bg-cyan-500/14 border-cyan-400/60"
                        : "nv-key-row border-transparent"
                    }`}
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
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
                        <div className="text-[10.5px] text-slate-400 truncate">
                          {loc.city ? `${loc.city} • ` : ""}
                          {loc.online ? `Онлайн (${loc.load_percent}%)` : "Обслуживание"}
                        </div>
                      </div>
                    </div>
                    <span
                      className={`w-3.5 h-3.5 rounded-full border flex items-center justify-center shrink-0 ${
                        selected
                          ? "border-cyan-400 bg-cyan-500"
                          : "border-slate-500 bg-transparent"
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
        <div className="p-3 rounded-xl nv-stats-strip space-y-1.5 text-[11px]">
          <div className="flex items-center justify-between gap-2">
            <span className="text-slate-400">Тариф:</span>
            <span className="font-bold text-white">
              {activeBuyPlan?.name} — {activeBuyPlan?.price}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-slate-400">Лимит:</span>
            <span className="font-semibold text-amber-300">
              {formatDevicesLabel(
                Math.max(1, activeBuyPlan?.max_devices || activeDevices || 1)
              )}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-slate-400">Протокол:</span>
            <span className="font-mono font-bold text-emerald-300">Veil Hybrid</span>
          </div>
          {activeBuyLocation && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Локация:</span>
              <span className="font-semibold text-cyan-200 truncate">
                {countryCodeToFlag(activeBuyLocation.country_code)} {activeBuyLocation.name}
                {activeBuyLocation.city ? ` • ${activeBuyLocation.city}` : ""}
              </span>
            </div>
          )}
        </div>
      </div>

      {/* Bottom Action Bar */}
      <div className="px-4 py-3 border-t border-white/10 space-y-1.5 shrink-0">
        {(() => {
          const PAYMENT_CHECKOUT_ENABLED = false;
          return (
            <>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={buyBusy}
                  onClick={onClose}
                  className="px-3.5 py-2.5 rounded-xl nv-tonal-btn disabled:opacity-45 text-xs font-semibold text-slate-300 cursor-pointer"
                >
                  Отмена
                </button>
                <button
                  type="button"
                  disabled={!PAYMENT_CHECKOUT_ENABLED || buyBusy || !activeBuyLocation}
                  onClick={() => {
                    if (PAYMENT_CHECKOUT_ENABLED) void handleProceedToPayment();
                  }}
                  className={
                    PAYMENT_CHECKOUT_ENABLED
                      ? "flex-1 py-2.5 px-4 rounded-xl bg-gradient-to-r from-amber-500 via-yellow-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 disabled:opacity-45 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-md shadow-amber-500/20 transition"
                      : "flex-1 py-2.5 px-4 rounded-xl nv-tonal-btn text-xs font-extrabold text-slate-400 flex items-center justify-center gap-1.5 cursor-not-allowed opacity-60"
                  }
                >
                  {PAYMENT_CHECKOUT_ENABLED ? (
                    buyBusy ? (
                      <RefreshCw className="w-4 h-4 animate-spin" />
                    ) : (
                      <CreditCard className="w-4 h-4" />
                    )
                  ) : (
                    <Lock className="w-3.5 h-3.5 text-slate-400" />
                  )}
                  <span>{buyBusy ? "Переход к оплате..." : "Перейти к оплате"}</span>
                </button>
              </div>
              {!PAYMENT_CHECKOUT_ENABLED && (
                <div className="text-center text-[10.5px] font-medium text-amber-300/80">
                  Оплата в разработке — скоро будет доступна
                </div>
              )}
            </>
          );
        })()}
      </div>
    </div>
  );
};

export const PremiumTab: React.FC<PremiumTabProps> = ({
  premium,
  status,
  routing,
  isLightTheme,
  onPremiumUpdated,
  onStatusUpdated,
  onDisconnect,
  onOpenBuyModal,
  showNotice,
}) => {
  const [apiUrlInput, setApiUrlInput] = useState(premium.api_url || DEFAULT_PREMIUM_API_URL);
  const [keyInput, setKeyInput] = useState("");
  const [showAddKeyForm, setShowAddKeyForm] = useState(false);
  const [busyAction, setBusyAction] = useState<
    "idle" | "activating" | "syncing" | "pinging" | "logout" | "connecting"
  >("idle");
  const [busySubId, setBusySubId] = useState<string | null>(null);
  const [connectingProfileId, setConnectingProfileId] = useState<string | null>(null);
  const [selectedProtoFilter, setSelectedProtoFilter] = useState<string>("all");
  const [selectedServerProtoMap, setSelectedServerProtoMap] = useState<Record<string, string>>({});

  const isActive = premium.status === "active";
  const resolvedDefaultApiUrl = (DEFAULT_PREMIUM_API_URL || premium.api_url || "").trim();

  // Silently sync latest tariff cards & announcement when Premium tab opens
  useEffect(() => {
    if (!resolvedDefaultApiUrl) return;
    let cancelled = false;
    invoke<PremiumSubscriptionState>("premium_fetch_plans", {
      apiUrl: resolvedDefaultApiUrl,
    })
      .then((fresh) => {
        if (!cancelled) onPremiumUpdated(fresh);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [resolvedDefaultApiUrl]);

  const syncedPlanSummary = useMemo(() => {
    const src = premium.plans && premium.plans.length > 0 ? premium.plans : PREMIUM_PLANS;
    const devs = Array.from(
      new Set(src.map((p) => Math.max(1, Number(p.max_devices) || 1)))
    ).sort((a, b) => a - b);
    return {
      devicesText: formatDeviceListRu(devs),
    };
  }, [premium.plans]);

  const allSubscriptions: PremiumSubscriptionEntry[] = useMemo(() => {
    if (premium.subscriptions && premium.subscriptions.length > 0) {
      return premium.subscriptions;
    }
    if (isActive || premium.key_masked) {
      return [
        {
          id: premium.key_masked || "sub_primary",
          api_url: premium.api_url,
          key_masked: premium.key_masked,
          status: premium.status,
          plan_name: premium.plan_name,
          expires_at: premium.expires_at,
          expires_ts: premium.expires_ts,
          days_left: premium.days_left,
          max_devices: premium.max_devices,
          used_devices: premium.used_devices,
          devices: premium.devices || [],
          last_sync_at: premium.last_sync_at,
          servers: premium.servers || [],
          safe_profiles: premium.safe_profiles || [],
        },
      ];
    }
    return [];
  }, [premium, isActive]);

  const activeSubsCount = useMemo(
    () => allSubscriptions.filter((s) => s.status === "active").length,
    [allSubscriptions]
  );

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
      setShowAddKeyForm(false);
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

  const handleSync = async (subscriptionId?: string) => {
    setBusyAction("syncing");
    setBusySubId(subscriptionId || null);
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_sync", {
        subscriptionId: subscriptionId || null,
      });
      onPremiumUpdated(next);
      showNotice(
        "success",
        next.status === "active"
          ? `Подписки синхронизированы • Протоколов: ${next.safe_profiles.length}`
          : "Статус подписки обновлён"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
      setBusySubId(null);
    }
  };

  const handleLogout = async (subscriptionId?: string) => {
    setBusyAction("logout");
    setBusySubId(subscriptionId || null);
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_logout", {
        subscriptionId: subscriptionId || null,
      });
      onPremiumUpdated(next);
      showNotice("info", "Устройство отвязано от премиум-подписки");
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
      setBusySubId(null);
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
      {/* Header Hero Banner — Modern Borderless Style */}
      <div
        data-tour="premium-card"
        className={`relative overflow-hidden p-4 rounded-2xl nv-vps-card space-y-3 ${
          isLightTheme
            ? isActive
              ? "bg-gradient-to-br from-amber-50/95 via-white to-emerald-50/75"
              : "bg-gradient-to-br from-amber-50/90 via-white to-amber-50/50"
            : isActive
            ? "bg-gradient-to-br from-amber-500/12 via-transparent to-emerald-500/8"
            : "bg-gradient-to-br from-amber-500/10 via-transparent to-indigo-500/8"
        }`}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div className="w-10 h-10 rounded-xl bg-gradient-to-br from-amber-400 via-yellow-500 to-orange-500 flex items-center justify-center text-slate-950 shadow-lg shadow-amber-500/20 shrink-0">
            <Crown className="w-5 h-5" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2 flex-wrap">
              <h2 className="text-sm font-extrabold text-white tracking-tight">
                NeuroVeil Premium
              </h2>
              {isActive ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-emerald-500/16 text-emerald-800"
                      : "bg-emerald-500/18 text-emerald-300"
                  }`}
                >
                  {activeSubsCount > 1
                    ? `Активно подписок: ${activeSubsCount}`
                    : `Активен • ${premium.plan_name || "Premium"}`}
                </span>
              ) : premium.status === "expired" ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-amber-500/18 text-amber-800"
                      : "bg-amber-500/18 text-amber-300"
                  }`}
                >
                  Срок истёк
                </span>
              ) : premium.status === "revoked" ? (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full font-bold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-rose-500/16 text-rose-800"
                      : "bg-rose-500/18 text-rose-300"
                  }`}
                >
                  Заблокирована
                </span>
              ) : (
                <span
                  className={`text-[10px] px-2 py-0.5 rounded-full font-semibold whitespace-nowrap ${
                    isLightTheme
                      ? "bg-amber-500/18 text-amber-900"
                      : "bg-amber-500/16 text-amber-200"
                  }`}
                >
                  Серверы в 1 клик
                </span>
              )}
            </div>
            <p className="text-[11px] text-slate-300 mt-0.5 leading-snug">
              {isActive
                ? "Выделенные премиум-локации со скрытыми конфигами и автообновлением."
                : "Активируйте ключ подписки для доступа к быстрым серверам Veil Hybrid."}
            </p>
          </div>
        </div>

        {/* All Subscriptions List (supports 1 or multiple subscriptions simultaneously) */}
        {allSubscriptions.length > 0 && (
          <div className="space-y-2">
            {allSubscriptions.length > 1 && (
              <div className="flex items-center justify-between gap-2 pt-0.5">
                <span className="text-[10.5px] font-bold uppercase tracking-wider text-amber-300">
                  Ваши подписки ({allSubscriptions.length})
                </span>
                <button
                  type="button"
                  disabled={busyAction !== "idle"}
                  onClick={() => void handleSync()}
                  className="h-6 px-2 rounded-lg nv-tonal-btn text-[10px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                >
                  <RefreshCw
                    className={`w-3 h-3 ${
                      busyAction === "syncing" && busySubId === null ? "animate-spin" : ""
                    }`}
                  />
                  <span>Обновить все</span>
                </button>
              </div>
            )}

            {allSubscriptions.map((sub) => {
              const subActive = sub.status === "active";
              const isSyncingThis = busyAction === "syncing" && busySubId === sub.id;
              const isLoggingOutThis = busyAction === "logout" && busySubId === sub.id;
              const subLocations = (sub.servers || [])
                .map((s) => `${countryCodeToFlag(s.country_code)} ${s.country_name || s.name}`)
                .filter(Boolean);

              return (
                <div key={sub.id} className="nv-stats-strip rounded-xl p-2.5 space-y-2 text-[11px]">
                  <div className="flex items-center justify-between gap-2 flex-wrap">
                    <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                      <span className="font-bold text-white truncate">
                        {sub.plan_name || "Premium"}
                      </span>
                      <span
                        className={`text-[9.5px] px-1.5 py-0.5 rounded-full font-bold whitespace-nowrap ${
                          subActive
                            ? isLightTheme
                              ? "bg-emerald-500/16 text-emerald-800"
                              : "bg-emerald-500/18 text-emerald-300"
                            : sub.status === "expired"
                            ? isLightTheme
                              ? "bg-amber-500/18 text-amber-800"
                              : "bg-amber-500/18 text-amber-300"
                            : isLightTheme
                            ? "bg-rose-500/16 text-rose-800"
                            : "bg-rose-500/18 text-rose-300"
                        }`}
                      >
                        {subActive
                          ? "Активна"
                          : sub.status === "expired"
                          ? "Срок истёк"
                          : "Заблокирована"}
                      </span>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        disabled={busyAction !== "idle"}
                        onClick={() => void handleSync(sub.id)}
                        className="h-6 px-2 rounded-lg nv-tonal-btn text-[10px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                        title="Обновить эту подписку"
                      >
                        <RefreshCw className={`w-3 h-3 ${isSyncingThis ? "animate-spin" : ""}`} />
                        <span>Обновить</span>
                      </button>
                      <button
                        type="button"
                        disabled={busyAction !== "idle"}
                        onClick={() => void handleLogout(sub.id)}
                        className="h-6 px-2 rounded-lg bg-rose-500/14 hover:bg-rose-500/24 text-[10px] font-semibold text-rose-300 flex items-center gap-1 cursor-pointer disabled:opacity-50 transition"
                        title="Отвязать устройство от этой подписки"
                      >
                        <LogOut className={`w-3 h-3 ${isLoggingOutThis ? "animate-pulse" : ""}`} />
                        <span>Выйти</span>
                      </button>
                    </div>
                  </div>

                  <div className="grid grid-cols-2 gap-1.5">
                    <div className="px-1.5 py-0.5 rounded-lg text-slate-300 truncate">
                      <span className="text-slate-400">Ключ: </span>
                      <b className="font-mono text-amber-300">{sub.key_masked || "NV-PREM-••••"}</b>
                    </div>
                    <div className="px-1.5 py-0.5 rounded-lg text-slate-300 truncate">
                      <span className="text-slate-400">До: </span>
                      <b className="text-emerald-300">{formatExpiryDate(sub.expires_at)}</b>{" "}
                      <span className="text-slate-400 text-[10px]">({sub.days_left} д.)</span>
                    </div>
                    <div className="px-1.5 py-0.5 rounded-lg text-slate-300 truncate">
                      <span className="text-slate-400">Устройства: </span>
                      <b className="text-cyan-300">
                        {sub.used_devices} / {sub.max_devices || 1}
                      </b>
                    </div>
                    <div className="px-1.5 py-0.5 rounded-lg bg-emerald-500/10 text-emerald-300 flex items-center gap-1.5 truncate">
                      <Lock className="w-3 h-3 shrink-0" />
                      <span className="truncate font-semibold">Конфиги скрыты</span>
                    </div>
                  </div>

                  {subLocations.length > 0 && (
                    <div className="text-[10px] text-slate-400 px-1.5 truncate">
                      Локации: <span className="text-slate-200">{subLocations.join(", ")}</span>
                    </div>
                  )}
                </div>
              );
            })}

            <button
              type="button"
              onClick={() => setShowAddKeyForm((v) => !v)}
              className="w-full h-8 px-3 rounded-xl nv-tonal-btn text-[11px] font-semibold text-amber-300 flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
              <span>{showAddKeyForm ? "Скрыть ввод ключа" : "Активировать ещё ключ подписки"}</span>
            </button>
          </div>
        )}

        {/* Announcement from admin */}
        {premium.announcement && (
          <div className="p-2.5 rounded-xl bg-cyan-500/12 text-[11px] text-cyan-200 flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-cyan-400 shrink-0" />
            <span>{premium.announcement}</span>
          </div>
        )}
      </div>

      {/* Activation Card (shown when no subscriptions yet OR when user clicks "Активировать ещё ключ") */}
      {(allSubscriptions.length === 0 || showAddKeyForm) && (
        <div className="p-4 rounded-2xl nv-vps-card space-y-3">
          <div className="flex items-center gap-2">
            <div className="w-7 h-7 rounded-lg bg-amber-500/14 flex items-center justify-center text-amber-400 shrink-0">
              <Key className="w-3.5 h-3.5" />
            </div>
            <h3 className="text-xs font-bold text-white uppercase tracking-wider">
              {allSubscriptions.length > 0
                ? "Добавить ещё ключ подписки"
                : "Активация по ключу подписки"}
            </h3>
          </div>
          {!resolvedDefaultApiUrl && (
            <input
              type="text"
              value={apiUrlInput}
              onChange={(e) => setApiUrlInput(e.target.value)}
              placeholder="Адрес сервера активации (http://IP:8448 или https://api.domain.com)"
              className="w-full px-3 py-2 rounded-xl nv-stats-strip border border-transparent focus:border-amber-400/60 text-xs font-mono text-slate-200 placeholder-slate-500 focus:outline-none select-text transition"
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
              className="flex-1 px-3.5 py-2.5 rounded-xl nv-stats-strip border border-transparent focus:border-amber-400/60 text-xs font-mono text-amber-200 tracking-wider placeholder-slate-500 focus:outline-none select-text transition"
            />
            <button
              type="button"
              disabled={busyAction !== "idle" || !keyInput.trim()}
              onClick={() => void handleActivate()}
              className="px-5 py-2.5 rounded-xl bg-gradient-to-r from-amber-500 via-yellow-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 disabled:opacity-45 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-md shadow-amber-500/20 whitespace-nowrap transition"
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
          <p className="text-[10.5px] text-slate-400 leading-relaxed">
            После активации это устройство привяжется к подписке, а ваш премиум-протокол автоматически появится в общем списке ключей.
          </p>
        </div>
      )}

      {/* Active Premium Locations List */}
      {isActive && (
        <div className="p-3.5 rounded-2xl nv-vps-card space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2 flex-wrap">
              <h3 className="text-[11px] font-bold uppercase tracking-wider text-amber-300 flex items-center gap-1.5">
                <Globe className="w-3.5 h-3.5" />
                <span>Премиум-локации ({filteredServers.length})</span>
              </h3>
              {availableProtocols.length > 1 && (
                <div className="flex items-center gap-1 flex-wrap">
                  <button
                    type="button"
                    onClick={() => setSelectedProtoFilter("all")}
                    className={`px-2 py-0.5 rounded-lg text-[10px] font-semibold cursor-pointer nv-preset-chip ${
                      selectedProtoFilter === "all" ? "is-active" : ""
                    }`}
                  >
                    Все
                  </button>
                  {availableProtocols.map((proto) => (
                    <button
                      key={proto}
                      type="button"
                      onClick={() => setSelectedProtoFilter(proto)}
                      className={`px-2 py-0.5 rounded-lg text-[10px] font-semibold cursor-pointer nv-preset-chip ${
                        selectedProtoFilter === proto ? "is-active" : ""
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
              className="h-7 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-cyan-300 flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
            >
              <Activity
                className={`w-3.5 h-3.5 ${busyAction === "pinging" ? "animate-pulse" : ""}`}
              />
              <span>{busyAction === "pinging" ? "Замер..." : "Замерить пинг"}</span>
            </button>
          </div>

          {filteredServers.length === 0 ? (
            <div className="p-5 rounded-xl nv-stats-strip text-center space-y-2">
              <Server className="w-7 h-7 text-slate-500 mx-auto" />
              <div className="text-xs font-bold text-white">Локации пока не добавлены</div>
              <p className="text-[11px] text-slate-400">
                Администратор ещё не опубликовал премиум-серверы или выберите другой фильтр протокола.
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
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
                    className={`p-3 rounded-xl nv-key-row space-y-2.5 ${
                      isConnectedHere ? "is-live" : ""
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
                        className={`h-8 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-40 transition shrink-0 ${
                          isConnectedHere
                            ? "bg-rose-500/18 hover:bg-rose-500/28 text-rose-200"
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
                              className={`px-2 py-0.5 rounded-md text-[10px] font-mono font-bold transition cursor-pointer ${
                                isPicked
                                  ? "border ring-1 ring-amber-400/40"
                                  : "nv-vps-chip hover:text-white"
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

      {/* Single Purchase Card -> Opens Standalone Modal Popup Window (like Auto-deploy) */}
      <div className="p-4 rounded-2xl nv-vps-card space-y-3">
        <div className="flex items-start justify-between gap-2.5">
          <div className="space-y-1 min-w-0">
            <div className="flex items-center gap-2">
              <div className="w-7 h-7 rounded-lg bg-amber-500/14 flex items-center justify-center text-amber-400 shrink-0">
                <ShieldCheck className="w-4 h-4" />
              </div>
              <h3 className="text-xs font-extrabold uppercase tracking-wider text-white">
                {isActive ? "Оформить ещё или продлить подписку" : "Подписка NeuroVeil Premium"}
              </h3>
            </div>
            <p className="text-[11px] text-slate-300 leading-snug pt-0.5">
              Тарифы на {syncedPlanSummary.devicesText} (протокол Veil Hybrid).
            </p>
          </div>
        </div>

        <ul className="nv-stats-strip rounded-xl p-3 space-y-1.5 text-[11px] text-slate-300">
          <li className="flex items-start gap-2">
            <Check className="w-3.5 h-3.5 text-emerald-400 shrink-0 mt-0.5" />
            <span>Протокол Veil Hybrid (QUIC / HTTP3) со скидками до 20%</span>
          </li>
          <li className="flex items-start gap-2">
            <Check className="w-3.5 h-3.5 text-emerald-400 shrink-0 mt-0.5" />
            <span>Автоматическое добавление в общий список и раздельное туннелирование</span>
          </li>
        </ul>

        <button
          type="button"
          onClick={onOpenBuyModal}
          className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-amber-500 via-yellow-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-md shadow-amber-500/20 transition"
        >
          <Crown className="w-4 h-4 text-slate-950" />
          <span>{isActive ? "Оформить или продлить подписку" : "Купить подписку"}</span>
        </button>
      </div>
    </div>
  );
};
