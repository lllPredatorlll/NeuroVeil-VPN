import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import QRCode from "qrcode";
import {
  Activity,
  AlertTriangle,
  ArrowLeft,
  Check,
  Clock,
  Copy,
  CreditCard,
  Crown,
  ExternalLink,
  Globe,
  Key,
  Lock,
  LogOut,
  Mail,
  Plus,
  Power,
  QrCode,
  RefreshCw,
  Server,
  ShieldCheck,
  Sparkles,
  X,
  Zap,
} from "lucide-react";
import {
  PremiumPaymentOrder,
  PremiumPaymentStatusResult,
  PremiumPlan,
  PremiumServerPublic,
  PremiumSubscriptionEntry,
  PremiumSubscriptionState,
  RoutingConfig,
  VpnStatus,
} from "../types";
import { getProtocolBadgeStyle, getProtocolMeta } from "../utils/protocols";

// === ТАРИФЫ И ОФИЦИАЛЬНЫЙ API НА ДОМЕНЕ (без ручного ввода URL у пользователя) ===
const DEFAULT_PREMIUM_API_URL = "https://api.neuroveil.net";

interface BuyLocationOption {
  id: string;
  name: string;
  country_code: string;
  city: string;
  online: boolean;
  load_percent: number;
  protocols: string[];
}

type PremiumDeviceTier = 1 | 3 | 5 | 7;

const PREMIUM_DEVICE_TIERS: Array<{
  devices: PremiumDeviceTier;
  monthlyRub: number;
}> = [
  { devices: 1, monthlyRub: 200 },
  { devices: 3, monthlyRub: 250 },
  { devices: 5, monthlyRub: 300 },
  { devices: 7, monthlyRub: 350 },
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
    discountPct: 15,
    badge: "Выгодно -15%",
  },
];

function formatDevicesLabel(count: number): string {
  if (count === 1) return "1 устройство";
  if (count >= 2 && count <= 4) return `${count} устройства`;
  return `${count} устройств`;
}

function formatRubPrice(amount: number): string {
  return `${Math.round(amount).toLocaleString("ru-RU").replace(/\u00a0/g, " ")} ₽`;
}

interface ComputedPremiumPlan extends PremiumPlan {
  priceRub: number;
  fullPriceRub: number;
  fullPrice: string;
  discountPct: number;
}

function buildPremiumPlansForDevices(devices: PremiumDeviceTier): ComputedPremiumPlan[] {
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

function buildAllDefaultPremiumPlans(): PremiumPlan[] {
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

const PREMIUM_PLANS: PremiumPlan[] = buildAllDefaultPremiumPlans();

interface PremiumTabProps {
  premium: PremiumSubscriptionState;
  status: VpnStatus;
  routing: RoutingConfig;
  isLightTheme: boolean;
  isMobilePlatform?: boolean;
  onPremiumUpdated: (next: PremiumSubscriptionState) => void;
  onStatusUpdated: (next: VpnStatus) => void;
  onDisconnect: () => Promise<void>;
  onOpenBuyModal: () => void;
  onScanQr?: () => void;
  showNotice: (type: "success" | "error" | "info", text: string) => void;
}

interface PremiumBuyPopupProps {
  premium: PremiumSubscriptionState;
  isLightTheme: boolean;
  onPremiumUpdated: (next: PremiumSubscriptionState) => void;
  onClose: () => void;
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

type BuyProtocolId = "veil" | "obscure";

const BUY_PROTOCOL_OPTIONS: Array<{
  id: BuyProtocolId;
  label: string;
  desc: string;
  recommended?: boolean;
}> = [
  {
    id: "veil",
    label: "Veil Hybrid",
    desc: "QUIC / H3 с авто-откатом на Stealth H2",
    recommended: true,
  },
  {
    id: "obscure",
    label: "Obscure",
    desc: "Stealth H2 / Split-HTTP через Cloudflare CDN",
  },
];

function normalizeBuyProtocolId(proto: string): BuyProtocolId | null {
  const p = (proto || "").trim().toLowerCase();
  if (p === "veil" || p === "veil_quic" || p === "veil_hybrid") return "veil";
  if (
    p === "obscure" ||
    p === "obscure_h2" ||
    p === "obscure_split" ||
    p === "obscure_stealth"
  ) {
    return "obscure";
  }
  return null;
}

function serverSupportsAnyBuyProtocol(protocols?: string[]): boolean {
  if (!protocols || protocols.length === 0) return true;
  return protocols.some((p) => normalizeBuyProtocolId(p) !== null);
}

const LEGACY_PENDING_PAYMENT_STORAGE_KEY = "nv_pending_payment_order_v1";

interface SavedPendingPayment {
  order: PremiumPaymentOrder;
  devices: number;
  locationLabel: string;
  protocolsLabel: string;
  email?: string;
}

interface RustSavedPendingPayment {
  order: PremiumPaymentOrder;
  devices: number;
  location_label: string;
  protocols_label: string;
  email?: string | null;
}

function readLegacyLocalStoragePendingPayment(): SavedPendingPayment | null {
  try {
    const raw = window.localStorage.getItem(LEGACY_PENDING_PAYMENT_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as SavedPendingPayment;
    if (!parsed?.order?.order_id || !parsed?.order?.order_secret || !parsed?.order?.pay_url) {
      window.localStorage.removeItem(LEGACY_PENDING_PAYMENT_STORAGE_KEY);
      return null;
    }
    const nowSec = Math.floor(Date.now() / 1000);
    if (parsed.order.expires_at > 0 && nowSec > parsed.order.expires_at + 120) {
      window.localStorage.removeItem(LEGACY_PENDING_PAYMENT_STORAGE_KEY);
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

let pendingPaymentPersistQueue: Promise<boolean> = Promise.resolve(true);

function persistPendingPayment(data: SavedPendingPayment | null): Promise<boolean> {
  const payload: RustSavedPendingPayment | null = data
    ? {
        order: data.order,
        devices: data.devices,
        location_label: data.locationLabel,
        protocols_label: data.protocolsLabel,
        email: data.email || null,
      }
    : null;
  const run = async (): Promise<boolean> => {
    try {
      await invoke("premium_set_pending_order", { pending: payload });
      // Only wipe legacy plaintext localStorage AFTER Rust DPAPI persistence succeeds
      try {
        window.localStorage.removeItem(LEGACY_PENDING_PAYMENT_STORAGE_KEY);
      } catch {}
      return true;
    } catch {
      return false;
    }
  };
  const next = pendingPaymentPersistQueue.then(run, run);
  pendingPaymentPersistQueue = next;
  return next;
}

export const PremiumBuyPopup: React.FC<PremiumBuyPopupProps> = ({
  premium,
  isLightTheme,
  onPremiumUpdated,
  onClose,
}) => {
  const [buyDevices, setBuyDevices] = useState<number>(1);
  const [buyPlanId, setBuyPlanId] = useState<string>("");
  const [buyLocationId, setBuyLocationId] = useState<string>("");
  const [buyProtocols, setBuyProtocols] = useState<BuyProtocolId[]>(["veil"]);
  const [catalogServers, setCatalogServers] = useState<PremiumServerPublic[]>([]);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);

  // Online payment (Lava.ru) state — restored securely from DPAPI-protected Rust state.json
  const [customerEmail, setCustomerEmail] = useState<string>("");
  const [creatingOrder, setCreatingOrder] = useState(false);
  const [paymentError, setPaymentError] = useState<string | null>(null);
  const [pendingOrder, setPendingOrder] = useState<PremiumPaymentOrder | null>(null);
  const [pendingOrderHydrated, setPendingOrderHydrated] = useState(false);
  const [pendingMeta, setPendingMeta] = useState<{
    devices: number;
    locationLabel: string;
    protocolsLabel: string;
    email?: string;
  } | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const legacy = readLegacyLocalStoragePendingPayment();
        const saved = await invoke<RustSavedPendingPayment | null>("premium_get_pending_order");
        if (cancelled) return;
        if (saved?.order?.order_id) {
          try {
            window.localStorage.removeItem(LEGACY_PENDING_PAYMENT_STORAGE_KEY);
          } catch {}
          setPendingOrder(saved.order);
          setPendingMeta({
            devices: saved.devices,
            locationLabel: saved.location_label,
            protocolsLabel: saved.protocols_label,
            email: saved.email || undefined,
          });
          if (saved.email) setCustomerEmail(saved.email);
        } else if (legacy) {
          // One-time seamless migration from legacy localStorage to DPAPI-protected Rust state.json
          await persistPendingPayment(legacy);
          if (cancelled) return;
          setPendingOrder(legacy.order);
          setPendingMeta({
            devices: legacy.devices,
            locationLabel: legacy.locationLabel,
            protocolsLabel: legacy.protocolsLabel,
            email: legacy.email,
          });
          if (legacy.email) setCustomerEmail(legacy.email);
        }
      } catch {
        // ignore if command unavailable
      } finally {
        if (!cancelled) setPendingOrderHydrated(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);
  const [orderStatus, setOrderStatus] = useState<"pending" | "expired" | "failed">("pending");
  const [checkingPayment, setCheckingPayment] = useState(false);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const [paidKey, setPaidKey] = useState<string | null>(null);
  const [paidQrDataUrl, setPaidQrDataUrl] = useState<string>("");
  const [copiedPaidKey, setCopiedPaidKey] = useState(false);
  const [paidSummary, setPaidSummary] = useState<{
    planName: string;
    devices: number;
    locationLabel: string;
    protocolsLabel: string;
    amountRub: number;
    email?: string;
    emailSent?: boolean;
  } | null>(null);
  const checkingOrderIdRef = useRef<string | null>(null);
  const checkingPaymentGenRef = useRef<number>(0);

  useEffect(() => {
    if (!paidKey) {
      setPaidQrDataUrl("");
      return;
    }
    let cancelled = false;
    const uri = `neuroveil-premium://${paidKey}`;
    QRCode.toDataURL(uri, {
      width: 220,
      margin: 2,
      color: { dark: "#0f172a", light: "#ffffff" },
    })
      .then((url) => {
        if (!cancelled) setPaidQrDataUrl(url);
      })
      .catch(() => {
        if (!cancelled) setPaidQrDataUrl("");
      });
    return () => {
      cancelled = true;
    };
  }, [paidKey]);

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

  const buyPopupMountedRef = useRef(true);
  useEffect(() => {
    buyPopupMountedRef.current = true;
    return () => {
      buyPopupMountedRef.current = false;
    };
  }, []);

  const fetchLiveCatalog = async () => {
    if (buyPopupMountedRef.current) {
      setCatalogLoading(true);
      setCatalogError(null);
    }
    try {
      const liveServers = await invoke<PremiumServerPublic[]>("premium_fetch_catalog", {
        apiUrl: DEFAULT_PREMIUM_API_URL,
      });
      if (!buyPopupMountedRef.current) return;
      try {
        const freshPrem = await invoke<PremiumSubscriptionState>("premium_get_state");
        if (buyPopupMountedRef.current) {
          onPremiumUpdated(freshPrem);
        }
      } catch {
        // ignore if secondary read fails; state-updated event also propagates
      }
      if (!buyPopupMountedRef.current) return;
      const list = (liveServers || []).filter((s) => serverSupportsAnyBuyProtocol(s.protocols));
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
      if (buyPopupMountedRef.current) {
        setCatalogError(String(err));
      }
    } finally {
      if (buyPopupMountedRef.current) {
        setCatalogLoading(false);
      }
    }
  };

  useEffect(() => {
    void fetchLiveCatalog();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const buyLocations: BuyLocationOption[] = useMemo(() => {
    const fallback = (premium.servers || []).filter((s) =>
      serverSupportsAnyBuyProtocol(s.protocols)
    );
    const source = catalogServers.length > 0 ? catalogServers : fallback;
    return source.map((s) => ({
      id: s.id,
      name: s.country_name || s.name,
      country_code: s.country_code,
      city: s.city,
      online: s.online,
      load_percent: s.load_percent,
      protocols: s.protocols || ["veil", "obscure"],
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

  const selectedPlanDevices = Math.max(1, Number(activeBuyPlan?.max_devices) || activeDevices || 1);
  const canMultiSelectProtocols = selectedPlanDevices >= 3;

  const availableBuyProtocols: BuyProtocolId[] = useMemo(() => {
    const allIds: BuyProtocolId[] = ["veil", "obscure"];
    if (!activeBuyLocation || !activeBuyLocation.protocols || activeBuyLocation.protocols.length === 0) {
      return allIds;
    }
    const availSet = new Set(
      activeBuyLocation.protocols
        .map((p) => normalizeBuyProtocolId(p))
        .filter((p): p is BuyProtocolId => p !== null)
    );
    const filtered = allIds.filter((id) => availSet.has(id));
    return filtered.length > 0 ? filtered : allIds;
  }, [activeBuyLocation]);

  const effectiveSelectedProtocols: BuyProtocolId[] = useMemo(() => {
    const valid = buyProtocols.filter((p) => availableBuyProtocols.includes(p));
    const base = valid.length > 0 ? valid : availableBuyProtocols.slice(0, 1);
    return canMultiSelectProtocols ? base : base.slice(0, 1);
  }, [buyProtocols, availableBuyProtocols, canMultiSelectProtocols]);

  useEffect(() => {
    if (!canMultiSelectProtocols && buyProtocols.length > 1) {
      setBuyProtocols((prev) => prev.slice(0, 1));
    }
  }, [canMultiSelectProtocols, buyProtocols.length]);

  const handleToggleBuyProtocol = (id: BuyProtocolId) => {
    if (!availableBuyProtocols.includes(id)) return;
    if (!canMultiSelectProtocols) {
      setBuyProtocols([id]);
      return;
    }
    if (effectiveSelectedProtocols.includes(id)) {
      if (effectiveSelectedProtocols.length <= 1) return;
      setBuyProtocols(effectiveSelectedProtocols.filter((p) => p !== id));
    } else {
      setBuyProtocols([...effectiveSelectedProtocols, id]);
    }
  };

  const paymentsAvailable = premium.payments_enabled !== false;
  const activeOrderIdRef = useRef<string | null>(pendingOrder?.order_id ?? null);
  useEffect(() => {
    activeOrderIdRef.current = pendingOrder?.order_id ?? null;
  }, [pendingOrder]);

  const checkPendingPayment = async (order: PremiumPaymentOrder, manual = false) => {
    if (checkingOrderIdRef.current === order.order_id) return;
    if (activeOrderIdRef.current !== order.order_id) return;
    const reqGen = ++checkingPaymentGenRef.current;
    checkingOrderIdRef.current = order.order_id;
    if (manual && buyPopupMountedRef.current) {
      setCheckingPayment(true);
      setPaymentError(null);
    }
    try {
      const res = await invoke<PremiumPaymentStatusResult>("premium_check_payment", {
        apiUrl: DEFAULT_PREMIUM_API_URL,
        orderId: order.order_id,
        orderSecret: order.order_secret,
      });
      if (!buyPopupMountedRef.current || activeOrderIdRef.current !== order.order_id) return;
      if (res.status === "paid") {
        activeOrderIdRef.current = null;
        await persistPendingPayment(null);
        if (!buyPopupMountedRef.current) return;
        if (res.premium) {
          onPremiumUpdated(res.premium);
        }
        setPaidKey(res.raw_sub_key || null);
        setPaidSummary({
          planName: order.plan_name || activeBuyPlan?.name || "Premium",
          devices: pendingMeta?.devices || selectedPlanDevices,
          locationLabel:
            pendingMeta?.locationLabel ||
            (activeBuyLocation
              ? `${countryCodeToFlag(activeBuyLocation.country_code)} ${activeBuyLocation.name}${
                  activeBuyLocation.city ? ` • ${activeBuyLocation.city}` : ""
                }`
              : ""),
          protocolsLabel:
            pendingMeta?.protocolsLabel ||
            effectiveSelectedProtocols.map((p) => getCompactProtocolName(p)).join(", "),
          amountRub: order.amount_rub,
          email: (res.customer_email || pendingMeta?.email || customerEmail.trim() || "").trim() || undefined,
          emailSent: Boolean(res.email_sent),
        });
        setPendingOrder(null);
        setPendingMeta(null);
        setPaymentError(null);
      } else if (res.status === "expired") {
        await persistPendingPayment(null);
        if (!buyPopupMountedRef.current || activeOrderIdRef.current !== order.order_id) return;
        setOrderStatus("expired");
        setPaymentError("Срок действия счёта истёк. Создайте новый счёт для оплаты.");
      } else if (res.status === "failed") {
        await persistPendingPayment(null);
        if (!buyPopupMountedRef.current || activeOrderIdRef.current !== order.order_id) return;
        setOrderStatus("failed");
        setPaymentError("Платёж отменён или отклонён. Вы можете создать новый счёт.");
      } else if (manual) {
        setPaymentError(
          "Оплата ещё не подтверждена платёжным шлюзом. Если вы уже оплатили, подождите 5–10 секунд."
        );
      }
    } catch (err: any) {
      if (manual && buyPopupMountedRef.current && activeOrderIdRef.current === order.order_id) {
        setPaymentError(String(err));
      }
    } finally {
      if (checkingOrderIdRef.current === order.order_id) {
        checkingOrderIdRef.current = null;
      }
      if (buyPopupMountedRef.current && checkingPaymentGenRef.current === reqGen) {
        setCheckingPayment(false);
      }
    }
  };

  useEffect(() => {
    if (!pendingOrder || orderStatus !== "pending") return;
    // Check immediately when restored/mounted, then poll every 4 seconds while visible
    void checkPendingPayment(pendingOrder, false);
    const timer = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) return;
      void checkPendingPayment(pendingOrder, false);
    }, 4000);
    const onVis = () => {
      if (typeof document !== "undefined" && !document.hidden) {
        void checkPendingPayment(pendingOrder, false);
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVis);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pendingOrder, orderStatus]);

  const handleStartPayment = async () => {
    if (!activeBuyPlan || !activeBuyLocation || effectiveSelectedProtocols.length === 0) return;
    const trimmedEmail = customerEmail.trim().toLowerCase();
    if (trimmedEmail && !/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(trimmedEmail)) {
      setPaymentError("Укажите корректный адрес электронной почты (например, name@example.com)");
      return;
    }
    setCreatingOrder(true);
    setPaymentError(null);
    try {
      const order = await invoke<PremiumPaymentOrder>("premium_create_payment", {
        apiUrl: DEFAULT_PREMIUM_API_URL,
        planId: activeBuyPlan.id,
        serverId: activeBuyLocation.id,
        protocols: effectiveSelectedProtocols,
        email: trimmedEmail || null,
      });
      if (!buyPopupMountedRef.current) return;
      const meta = {
        devices: selectedPlanDevices,
        locationLabel: `${countryCodeToFlag(activeBuyLocation.country_code)} ${activeBuyLocation.name}${
          activeBuyLocation.city ? ` • ${activeBuyLocation.city}` : ""
        }`,
        protocolsLabel: effectiveSelectedProtocols.map((p) => getCompactProtocolName(p)).join(", "),
        email: trimmedEmail || undefined,
      };
      await persistPendingPayment({ order, ...meta });
      if (!buyPopupMountedRef.current) return;
      activeOrderIdRef.current = order.order_id;
      checkingOrderIdRef.current = null;
      setCheckingPayment(false);
      setPendingMeta(meta);
      setPendingOrder(order);
      setOrderStatus("pending");
      setCopiedUrl(false);
      try {
        await invoke("open_external_url", { url: order.pay_url });
      } catch {
        // User can still open or copy the URL manually from the waiting screen
      }
    } catch (err: any) {
      if (buyPopupMountedRef.current) {
        setPaymentError(String(err));
      }
    } finally {
      if (buyPopupMountedRef.current) {
        setCreatingOrder(false);
      }
    }
  };

  const handleOpenPayUrl = async (url: string) => {
    try {
      await invoke("open_external_url", { url });
    } catch (err: any) {
      setPaymentError(String(err));
    }
  };

  const handleCopyPayUrl = async (url: string) => {
    try {
      await navigator.clipboard.writeText(url);
      setCopiedUrl(true);
      window.setTimeout(() => {
        if (buyPopupMountedRef.current) setCopiedUrl(false);
      }, 2000);
    } catch {
      // ignore clipboard errors
    }
  };

  const handleCopyPaidKey = async (keyText: string) => {
    try {
      await navigator.clipboard.writeText(keyText);
      setCopiedPaidKey(true);
      window.setTimeout(() => {
        if (buyPopupMountedRef.current) setCopiedPaidKey(false);
      }, 2200);
    } catch {
      // ignore clipboard errors
    }
  };

  const switcherGridCols =
    deviceTiers.length <= 2
      ? "grid-cols-2"
      : deviceTiers.length === 3
      ? "grid-cols-3"
      : "grid-cols-4";

  // === VIEW 3: SUCCESSFULLY PAID & ACTIVATED ===
  if (paidSummary) {
    return (
      <div className="flex-1 flex flex-col overflow-hidden min-h-0 w-full">
        <div className="flex-1 overflow-y-auto px-4 pb-4 pt-3 space-y-4 custom-scrollbar min-h-0">
          <div className="p-4 rounded-2xl nv-vps-card text-center space-y-2.5 border border-emerald-400/35">
            <div className="w-12 h-12 rounded-2xl bg-emerald-500/20 border border-emerald-400/45 text-emerald-300 flex items-center justify-center mx-auto">
              <ShieldCheck className="w-6 h-6" />
            </div>
            <div className="text-[15px] font-extrabold text-white">
              Подписка успешно активирована!
            </div>
            <div className="text-[11.5px] text-slate-300 leading-relaxed">
              Оплата подтверждена. Серверы уже добавлены на это устройство и готовы к подключению.
            </div>
          </div>

          {paidKey && (
            <div className="p-3.5 rounded-2xl nv-stats-strip space-y-2 border border-white/10">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[10.5px] font-bold uppercase tracking-wider text-amber-300 flex items-center gap-1.5">
                  <Key className="w-3.5 h-3.5" />
                  Ключ вашей подписки
                </span>
                <button
                  type="button"
                  onClick={() => void handleCopyPaidKey(paidKey)}
                  className="px-2.5 py-1 rounded-lg nv-tonal-btn text-[10.5px] font-bold text-cyan-200 flex items-center gap-1 cursor-pointer"
                >
                  {copiedPaidKey ? (
                    <>
                      <Check className="w-3 h-3 text-emerald-300" />
                      Скопировано
                    </>
                  ) : (
                    <>
                      <Copy className="w-3 h-3" />
                      Копировать
                    </>
                  )}
                </button>
              </div>
              <div className="p-2.5 rounded-xl bg-black/30 border border-white/10 font-mono text-[12px] font-bold text-emerald-300 text-center tracking-wider select-all break-all">
                {paidKey}
              </div>
              {paidQrDataUrl && (
                <div className="pt-1 flex flex-col items-center gap-2">
                  <div className="p-2.5 rounded-xl bg-white shadow-md">
                    <img
                      src={paidQrDataUrl}
                      alt="QR-код подписки NeuroVeil Premium"
                      className="w-40 h-40 block"
                    />
                  </div>
                  <div className="text-[10px] text-slate-400 text-center leading-snug">
                    Отсканируйте QR-код на смартфоне или другом устройстве для быстрого подключения
                  </div>
                </div>
              )}
              <div className="text-[10.5px] text-slate-400 leading-snug">
                Сохраните этот ключ — с его помощью вы сможете активировать подписку на других
                ваших устройствах (в пределах лимита тарифа) или восстановить доступ.
              </div>
            </div>
          )}

          {paidSummary.email && (
            <div className="p-2.5 px-3 rounded-xl bg-cyan-500/10 border border-cyan-400/30 flex items-start gap-2 text-[11px] text-cyan-200 leading-snug">
              <Mail className="w-4 h-4 text-cyan-300 shrink-0 mt-0.5" />
              <span>
                {paidSummary.emailSent ? (
                  <>
                    Дубликат ключа подписки отправлен на <b>{paidSummary.email}</b>.
                  </>
                ) : (
                  <>
                    Почта <b>{paidSummary.email}</b> привязана к заказу для дубликата ключа.
                  </>
                )}
              </span>
            </div>
          )}

          <div className="p-3 rounded-xl nv-stats-strip space-y-1.5 text-[11px]">
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Тариф:</span>
              <span className="font-bold text-white">
                {paidSummary.planName} — {formatRubPrice(paidSummary.amountRub)}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Устройств:</span>
              <span className="font-semibold text-amber-300">
                {formatDevicesLabel(paidSummary.devices)}
              </span>
            </div>
            {paidSummary.locationLabel && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-slate-400">Локация:</span>
                <span className="font-semibold text-cyan-200">{paidSummary.locationLabel}</span>
              </div>
            )}
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Протокол:</span>
              <span className="font-mono font-bold text-emerald-300">
                {paidSummary.protocolsLabel}
              </span>
            </div>
          </div>
        </div>

        <div className="px-4 py-3 border-t border-white/10 shrink-0">
          <button
            type="button"
            onClick={onClose}
            className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-emerald-500 to-cyan-500 hover:brightness-110 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-lg shadow-emerald-500/20"
          >
            <Check className="w-4 h-4 stroke-[2.6]" />
            <span>Готово — перейти к серверам</span>
          </button>
        </div>
      </div>
    );
  }

  // === VIEW 2: WAITING FOR PAYMENT CONFIRMATION ===
  if (pendingOrder) {
    const isTerminal = orderStatus === "expired" || orderStatus === "failed";
    return (
      <div className="flex-1 flex flex-col overflow-hidden min-h-0 w-full">
        <div className="flex-1 overflow-y-auto px-4 pb-4 pt-3 space-y-4 custom-scrollbar min-h-0">
          <div className="p-4 rounded-2xl nv-vps-card text-center space-y-2.5">
            <div
              className={`w-11 h-11 rounded-2xl flex items-center justify-center mx-auto border ${
                isTerminal
                  ? "bg-rose-500/15 border-rose-400/40 text-rose-300"
                  : "bg-amber-500/15 border-amber-400/40 text-amber-300"
              }`}
            >
              {isTerminal ? (
                <AlertTriangle className="w-5 h-5" />
              ) : (
                <RefreshCw className="w-5 h-5 animate-spin" />
              )}
            </div>
            <div className="text-[14px] font-extrabold text-white">
              {isTerminal ? "Счёт не оплачен" : "Ожидаем подтверждение оплаты"}
            </div>
            <div className="text-[11px] text-slate-300 leading-relaxed">
              {isTerminal
                ? "Срок действия счёта истёк или платёж был отменён. Вы можете вернуться и оформить новый счёт."
                : "Завершите оплату на странице Lava в браузере. На данный момент доступна оплата через кошелёк Lava — СБП и банковские карты скоро появятся. После оплаты подписка активируется автоматически."}
            </div>
          </div>

          <div className="p-3 rounded-xl nv-stats-strip space-y-1.5 text-[11px]">
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Сумма к оплате:</span>
              <span className="font-extrabold text-amber-300 text-[13px]">
                {formatRubPrice(pendingOrder.amount_rub)}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Тариф:</span>
              <span className="font-bold text-white">
                {pendingOrder.plan_name} •{" "}
                {formatDevicesLabel(pendingMeta?.devices || selectedPlanDevices)}
              </span>
            </div>
            {(pendingMeta?.locationLabel || activeBuyLocation) && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-slate-400">Локация:</span>
                <span className="font-semibold text-cyan-200 truncate">
                  {pendingMeta?.locationLabel ||
                    (activeBuyLocation
                      ? `${countryCodeToFlag(activeBuyLocation.country_code)} ${activeBuyLocation.name}${
                          activeBuyLocation.city ? ` • ${activeBuyLocation.city}` : ""
                        }`
                      : "")}
                </span>
              </div>
            )}
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Номер заказа:</span>
              <span className="font-mono text-[10.5px] text-slate-300">{pendingOrder.order_id}</span>
            </div>
            {pendingMeta?.email && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-slate-400">Почта (дубликат):</span>
                <span className="font-semibold text-cyan-200 truncate">{pendingMeta.email}</span>
              </div>
            )}
          </div>

          {!isTerminal && (
            <div className="grid grid-cols-2 gap-2">
              <button
                type="button"
                onClick={() => void handleOpenPayUrl(pendingOrder.pay_url)}
                className="py-2.5 px-3 rounded-xl nv-tonal-btn text-[11px] font-bold text-cyan-200 flex items-center justify-center gap-1.5 cursor-pointer"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                <span>Открыть оплату</span>
              </button>
              <button
                type="button"
                onClick={() => void handleCopyPayUrl(pendingOrder.pay_url)}
                className="py-2.5 px-3 rounded-xl nv-tonal-btn text-[11px] font-bold text-slate-200 flex items-center justify-center gap-1.5 cursor-pointer"
              >
                {copiedUrl ? (
                  <>
                    <Check className="w-3.5 h-3.5 text-emerald-300" />
                    <span>Скопировано</span>
                  </>
                ) : (
                  <>
                    <Copy className="w-3.5 h-3.5" />
                    <span>Ссылка</span>
                  </>
                )}
              </button>
            </div>
          )}

          {paymentError && (
            <div className="p-2.5 rounded-xl bg-rose-500/12 border border-rose-400/30 text-[11px] text-rose-200 leading-snug">
              {paymentError}
            </div>
          )}

          {!isTerminal && (
            <div className="text-center text-[10.5px] text-slate-400 flex items-center justify-center gap-1.5">
              <Clock className="w-3 h-3 text-slate-400" />
              <span>Автопроверка статуса каждые 4 секунды</span>
            </div>
          )}
        </div>

        <div className="px-4 py-3 border-t border-white/10 space-y-2 shrink-0">
          {isTerminal ? (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={async () => {
                  await persistPendingPayment(null);
                  setPendingOrder(null);
                  setPendingMeta(null);
                  setOrderStatus("pending");
                  setPaymentError(null);
                  onClose();
                }}
                className="px-3.5 py-2.5 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 cursor-pointer"
              >
                Отмена
              </button>
              <button
                type="button"
                onClick={async () => {
                  activeOrderIdRef.current = null;
                  checkingOrderIdRef.current = null;
                  await persistPendingPayment(null);
                  setPendingOrder(null);
                  setPendingMeta(null);
                  setOrderStatus("pending");
                  setPaymentError(null);
                  setCheckingPayment(false);
                }}
                className="flex-1 py-2.5 px-4 rounded-xl bg-gradient-to-r from-amber-400 to-orange-500 hover:brightness-110 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer"
              >
                <ArrowLeft className="w-3.5 h-3.5" />
                <span>Создать новый счёт</span>
              </button>
            </div>
          ) : (
            <>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    activeOrderIdRef.current = null;
                    checkingOrderIdRef.current = null;
                    await persistPendingPayment(null);
                    setPendingOrder(null);
                    setPendingMeta(null);
                    setOrderStatus("pending");
                    setPaymentError(null);
                    setCheckingPayment(false);
                    onClose();
                  }}
                  className="px-3.5 py-2.5 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 cursor-pointer"
                >
                  Отмена
                </button>
                <button
                  type="button"
                  disabled={checkingPayment}
                  onClick={() => void checkPendingPayment(pendingOrder, true)}
                  className="flex-1 py-2.5 px-4 rounded-xl bg-gradient-to-r from-emerald-500 to-cyan-500 hover:brightness-110 disabled:opacity-60 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${checkingPayment ? "animate-spin" : ""}`} />
                  <span>{checkingPayment ? "Проверяем..." : "Я оплатил — проверить"}</span>
                </button>
              </div>
              <button
                type="button"
                onClick={async () => {
                  activeOrderIdRef.current = null;
                  checkingOrderIdRef.current = null;
                  await persistPendingPayment(null);
                  setPendingOrder(null);
                  setPendingMeta(null);
                  setOrderStatus("pending");
                  setPaymentError(null);
                  setCheckingPayment(false);
                }}
                className="w-full py-1 text-[11px] font-medium text-slate-400 hover:text-slate-200 flex items-center justify-center gap-1 cursor-pointer transition"
              >
                <ArrowLeft className="w-3 h-3" />
                <span>Изменить тариф или локацию</span>
              </button>
            </>
          )}
        </div>
      </div>
    );
  }

  if (!pendingOrderHydrated) {
    return (
      <div className="flex-1 flex items-center justify-center p-6 text-xs text-slate-400">
        Загрузка...
      </div>
    );
  }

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
              Выберите устройства, локацию и протокол{" "}
              <b className="text-emerald-300">Veil Hybrid / Obscure</b>
            </div>
          </div>
        </div>

        {/* Payment Methods Notice */}
        <div
          className={`p-2.5 px-3 rounded-xl border flex items-start gap-2 text-[11px] leading-snug ${
            isLightTheme
              ? "bg-amber-500/12 border-amber-500/35 text-amber-950"
              : "bg-amber-500/10 border-amber-400/30 text-amber-200"
          }`}
        >
          <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
          <span>
            На данный момент доступна оплата через <b>Lava</b>. Оплата по <b>СБП</b> и{" "}
            <b>банковским картам</b> скоро появится.
          </span>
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
                    onClick={() => {
                      const prevDur = activeBuyPlan?.duration_days;
                      setBuyDevices(tier.devices);
                      if (prevDur) {
                        const match = tier.plans.find((p) => p.duration_days === prevDur);
                        if (match) setBuyPlanId(match.id);
                      }
                    }}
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
              <button
                type="button"
                onClick={() => void fetchLiveCatalog()}
                className="px-3 py-1.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-[11px] font-bold text-white cursor-pointer keep-white"
              >
                Повторить синхронизацию
              </button>
            </div>
          ) : buyLocations.length === 0 ? (
            <div className="p-4 rounded-xl nv-stats-strip text-center text-[11px] text-slate-400">
              Доступные серверы пока не добавлены.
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

        {/* 3. Protocol selection (1 protocol for 1 device, multi-select for 3+ devices) */}
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <label className="text-[11px] font-bold uppercase tracking-wider text-emerald-300">
              3. {canMultiSelectProtocols ? "Протоколы" : "Протокол"}
            </label>
            <span
              className={`text-[10px] px-2 py-0.5 rounded-full font-semibold ${
                canMultiSelectProtocols
                  ? isLightTheme
                    ? "bg-emerald-500/18 text-emerald-900"
                    : "bg-emerald-500/15 text-emerald-200"
                  : isLightTheme
                  ? "bg-slate-500/15 text-slate-700"
                  : "bg-slate-500/20 text-slate-300"
              }`}
            >
              {canMultiSelectProtocols
                ? `Можно несколько • выбрано ${effectiveSelectedProtocols.length}`
                : "1 протокол (тариф на 1 устр.)"}
            </span>
          </div>

          <div className="grid grid-cols-1 gap-1.5">
            {BUY_PROTOCOL_OPTIONS.map((opt) => {
              const available = availableBuyProtocols.includes(opt.id);
              const selected = effectiveSelectedProtocols.includes(opt.id);
              return (
                <button
                  key={opt.id}
                  type="button"
                  disabled={!available}
                  onClick={() => handleToggleBuyProtocol(opt.id)}
                  className={`w-full p-2.5 px-3 rounded-xl border text-left transition flex items-center justify-between gap-2 ${
                    !available
                      ? "nv-key-row border-transparent opacity-45 cursor-not-allowed"
                      : selected
                      ? isLightTheme
                        ? "bg-emerald-500/14 border-emerald-500/70 cursor-pointer"
                        : "bg-emerald-500/14 border-emerald-400/60 cursor-pointer"
                      : "nv-key-row border-transparent cursor-pointer hover:border-white/15"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span
                        className="text-[10px] px-1.5 py-0.5 rounded font-mono font-bold border"
                        style={getProtocolBadgeStyle(getProtocolMeta(opt.id), isLightTheme)}
                      >
                        {opt.label}
                      </span>
                      {opt.recommended && (
                        <span
                          className={`text-[9.5px] px-1.5 py-0.5 rounded-full font-bold border ${
                            isLightTheme
                              ? "bg-emerald-500/18 text-emerald-900 border-emerald-500/45"
                              : "bg-emerald-500/20 text-emerald-300 border-emerald-400/45"
                          }`}
                        >
                          Рекомендуется
                        </span>
                      )}
                      {!available && (
                        <span className="text-[10px] text-rose-300/80 font-medium">
                          Нет на сервере
                        </span>
                      )}
                    </div>
                    <div className="text-[10.5px] text-slate-400 mt-1 truncate">{opt.desc}</div>
                  </div>
                  <span
                    className={`w-4 h-4 ${
                      canMultiSelectProtocols ? "rounded" : "rounded-full"
                    } border flex items-center justify-center shrink-0 transition ${
                      selected
                        ? "border-emerald-400 bg-emerald-500 text-slate-950"
                        : "border-slate-500 bg-transparent"
                    }`}
                  >
                    {selected &&
                      (canMultiSelectProtocols ? (
                        <Check className="w-3 h-3 stroke-[3]" />
                      ) : (
                        <span className="w-1.5 h-1.5 rounded-full bg-white" />
                      ))}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* 4. Customer Email for duplicate subscription key */}
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="nv-premium-buy-email"
              className="text-[11px] font-bold uppercase tracking-wider text-cyan-300 flex items-center gap-1.5"
            >
              <Mail className="w-3.5 h-3.5" />
              <span>4. Электронная почта</span>
            </label>
            <span className="text-[10px] text-slate-400 font-medium">для дубликата ключа</span>
          </div>
          <input
            id="nv-premium-buy-email"
            type="email"
            value={customerEmail}
            onChange={(e) => {
              setCustomerEmail(e.target.value);
              if (paymentError) setPaymentError(null);
            }}
            placeholder="name@example.com"
            autoComplete="email"
            className="w-full px-3 py-2.5 rounded-xl nv-stats-strip border border-white/10 focus:border-cyan-400/60 text-xs text-white placeholder-slate-500 focus:outline-none select-text transition"
          />
          <div className="text-[10.5px] text-slate-400 leading-snug">
            После оплаты на эту почту автоматически придёт копия ключа подписки, чтобы вы могли
            легко перенести её на другие устройства.
          </div>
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
              {formatDevicesLabel(selectedPlanDevices)}
            </span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <span className="text-slate-400">
              {effectiveSelectedProtocols.length > 1 ? "Протоколы:" : "Протокол:"}
            </span>
            <span className="font-mono font-bold text-emerald-300 text-right">
              {effectiveSelectedProtocols.map((p) => getCompactProtocolName(p)).join(", ")}
            </span>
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
          {customerEmail.trim() && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-slate-400">Почта (дубликат):</span>
              <span className="font-semibold text-cyan-200 truncate">{customerEmail.trim()}</span>
            </div>
          )}
        </div>
      </div>

      {/* Bottom Action Bar */}
      <div className="px-4 py-3 border-t border-white/10 space-y-1.5 shrink-0">
        {paymentError && (
          <div className="p-2 rounded-xl bg-rose-500/12 border border-rose-400/30 text-[10.5px] text-rose-200 leading-snug">
            {paymentError}
          </div>
        )}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onClose}
            className="px-3.5 py-2.5 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 cursor-pointer"
          >
            Отмена
          </button>
          <button
            type="button"
            disabled={
              creatingOrder ||
              catalogLoading ||
              !activeBuyPlan ||
              !activeBuyLocation ||
              effectiveSelectedProtocols.length === 0 ||
              !paymentsAvailable
            }
            onClick={() => void handleStartPayment()}
            className={`flex-1 py-2.5 px-4 rounded-xl text-xs font-extrabold flex items-center justify-center gap-1.5 transition ${
              !paymentsAvailable || !activeBuyLocation || !activeBuyPlan
                ? "nv-tonal-btn text-slate-400 cursor-not-allowed opacity-60"
                : "bg-gradient-to-r from-amber-400 via-yellow-400 to-orange-500 text-slate-950 hover:brightness-110 shadow-lg shadow-amber-500/20 cursor-pointer disabled:opacity-60"
            }`}
          >
            {creatingOrder ? (
              <>
                <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                <span>Создаём счёт...</span>
              </>
            ) : !paymentsAvailable ? (
              <>
                <Lock className="w-3.5 h-3.5 text-slate-400" />
                <span>Оплата временно отключена</span>
              </>
            ) : (
              <>
                <CreditCard className="w-3.5 h-3.5" />
                <span>
                  Оплатить{activeBuyPlan?.price ? ` • ${activeBuyPlan.price}` : ""}
                </span>
              </>
            )}
          </button>
        </div>
        <div className="text-center text-[10px] font-medium text-slate-400">
          {paymentsAvailable
            ? "Сейчас доступна оплата через Lava (СБП и банковские карты скоро). Активация автоматическая."
            : "Платёжный шлюз ещё настраивается на сервере — скоро оплата станет доступна."}
        </div>
      </div>
    </div>
  );
};

function formatTrialCountdown(totalSec: number): string {
  const s = Math.max(0, Math.floor(totalSec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const pad = (n: number) => String(n).padStart(2, "0");
  if (h > 0) return `${h}ч ${pad(m)}м ${pad(sec)}с`;
  return `${pad(m)}м ${pad(sec)}с`;
}

export const PremiumTab: React.FC<PremiumTabProps> = ({
  premium,
  status,
  routing,
  isLightTheme,
  isMobilePlatform = false,
  onPremiumUpdated,
  onStatusUpdated,
  onDisconnect,
  onOpenBuyModal,
  onScanQr,
  showNotice,
}) => {
  const [keyInput, setKeyInput] = useState("");
  const [showAddKeyForm, setShowAddKeyForm] = useState(false);
  const [busyAction, setBusyAction] = useState<
    "idle" | "activating" | "trial" | "syncing" | "pinging" | "logout" | "connecting"
  >("idle");
  const [busySubId, setBusySubId] = useState<string | null>(null);
  const [connectingProfileId, setConnectingProfileId] = useState<string | null>(null);
  const [copiedClientIdFor, setCopiedClientIdFor] = useState<string | null>(null);
  const [qrBusySubId, setQrBusySubId] = useState<string | null>(null);
  const [qrModalSub, setQrModalSub] = useState<{
    planName: string;
    keyMasked: string;
    devicesLabel: string;
    qrDataUrl: string;
  } | null>(null);
  const [selectedProtoFilter, setSelectedProtoFilter] = useState<string>("all");
  const [selectedServerProtoMap, setSelectedServerProtoMap] = useState<Record<string, string>>({});
  const [nowSec, setNowSec] = useState<number>(() => Math.floor(Date.now() / 1000));

  const isActive = premium.status === "active";

  const computeLiveDaysLeft = (expiresTs: number | undefined, fallbackDays: number): number => {
    if (expiresTs && expiresTs > 0) {
      return expiresTs > nowSec
        ? Math.max(0, Math.floor((expiresTs - nowSec + 86399) / 86400))
        : 0;
    }
    return fallbackDays || 0;
  };

  useEffect(() => {
    const tick = () => setNowSec(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(tick, 60_000);
    window.addEventListener("focus", tick);
    document.addEventListener("visibilitychange", tick);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", tick);
      document.removeEventListener("visibilitychange", tick);
    };
  }, []);

  const handleOpenBuyWithNotice = () => {
    showNotice(
      "info",
      "На данный момент доступна оплата через Lava. СБП и банковские карты скоро появятся."
    );
    onOpenBuyModal();
  };

  // Silently sync latest tariff cards, active subscriptions & anti-reinstall Free Trial status sequentially
  useEffect(() => {
    let cancelled = false;
    (async () => {
      let latestState: PremiumSubscriptionState = premium;
      try {
        const freshPlans = await invoke<PremiumSubscriptionState>("premium_fetch_plans", {
          apiUrl: DEFAULT_PREMIUM_API_URL,
        });
        latestState = freshPlans;
        if (!cancelled) onPremiumUpdated(freshPlans);
      } catch {
        // ignore offline fetch error
      }
      if (cancelled) return;
      try {
        const freshTrial = await invoke<PremiumSubscriptionState>("premium_check_trial_status");
        latestState = freshTrial;
        if (!cancelled) onPremiumUpdated(freshTrial);
      } catch {
        // ignore offline trial status check
      }
      if (cancelled) return;
      const hasSubs =
        latestState.status === "active" ||
        Boolean(latestState.key_masked) ||
        (latestState.subscriptions && latestState.subscriptions.length > 0);
      if (hasSubs) {
        try {
          const freshSynced = await invoke<PremiumSubscriptionState>("premium_sync", {
            subscriptionId: null,
          });
          if (!cancelled) onPremiumUpdated(freshSynced);
        } catch {
          // ignore offline sync error
        }
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const syncedPlanSummary = useMemo(() => {
    const src = premium.plans && premium.plans.length > 0 ? premium.plans : PREMIUM_PLANS;
    const devs = Array.from(
      new Set(src.map((p) => Math.max(1, Number(p.max_devices) || 1)))
    ).sort((a, b) => a - b);
    return {
      devicesText: formatDeviceListRu(devs),
    };
  }, [premium.plans]);

  const isLegacySyntheticSub = !(premium.subscriptions && premium.subscriptions.length > 0);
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
          is_trial: premium.is_trial,
          remaining_sec: premium.remaining_sec,
          servers: premium.servers || [],
          safe_profiles: premium.safe_profiles || [],
        },
      ];
    }
    return [];
  }, [premium, isActive]);

  const activeTrialSub = useMemo(
    () => allSubscriptions.find((s) => s.is_trial && s.status === "active") || null,
    [allSubscriptions]
  );
  const hasPaidActiveSub = useMemo(
    () => allSubscriptions.some((s) => !s.is_trial && s.status === "active"),
    [allSubscriptions]
  );
  const trialBaseSec = activeTrialSub?.remaining_sec ?? (premium.is_trial && isActive ? premium.remaining_sec ?? 0 : 0);
  const [trialRemainingSec, setTrialRemainingSec] = useState<number>(trialBaseSec);

  // Wall-clock deadline countdown so OS sleep/suspend never drifts, pausing ticks while hidden
  useEffect(() => {
    if (!activeTrialSub || trialBaseSec <= 0) {
      setTrialRemainingSec(0);
      return;
    }
    let cancelled = false;
    const deadlineEpochMs =
      activeTrialSub.expires_ts && activeTrialSub.expires_ts > 0
        ? activeTrialSub.expires_ts * 1000
        : Date.now() + trialBaseSec * 1000;

    const computeRemaining = () =>
      Math.max(0, Math.floor((deadlineEpochMs - Date.now()) / 1000));

    setTrialRemainingSec(computeRemaining());
    let syncedExpired = false;

    const tick = () => {
      if (typeof document !== "undefined" && document.hidden) return;
      const next = computeRemaining();
      setTrialRemainingSec(next);
      if (next === 0 && !syncedExpired) {
        syncedExpired = true;
        window.clearInterval(timer);
        invoke<PremiumSubscriptionState>("premium_sync", {
          subscriptionId: isLegacySyntheticSub ? null : activeTrialSub.id,
        })
          .then((fresh) => {
            if (!cancelled) onPremiumUpdated(fresh);
          })
          .catch(() => {});
      }
    };

    const timer = window.setInterval(tick, 1000);
    const onVis = () => {
      if (typeof document !== "undefined" && !document.hidden) tick();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVis);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTrialSub?.id, activeTrialSub?.expires_ts, trialBaseSec, isLegacySyntheticSub]);

  const trialDurationMin = Math.max(10, Number(premium.trial_duration_minutes) || 120);
  const trialDurationLabel =
    trialDurationMin % 60 === 0
      ? `${trialDurationMin / 60} ч`
      : `${trialDurationMin} мин`;

  const handleActivateTrial = async () => {
    setBusyAction("trial");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_activate_trial");
      onPremiumUpdated(next);
      showNotice(
        "success",
        `Бесплатный доступ (${trialDurationLabel}) активирован! Серверы уже доступны ниже и в списке туннелей.`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBusyAction("idle");
    }
  };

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

  useEffect(() => {
    if (selectedProtoFilter !== "all" && !availableProtocols.includes(selectedProtoFilter)) {
      setSelectedProtoFilter("all");
    }
  }, [selectedProtoFilter, availableProtocols]);

  const filteredServers = useMemo(() => {
    return (premium.servers || []).filter((srv) => {
      if (selectedProtoFilter === "all") return true;
      return (srv.protocols || []).includes(selectedProtoFilter);
    });
  }, [premium.servers, selectedProtoFilter]);

  const handleActivate = async () => {
    if (!keyInput.trim()) {
      showNotice("error", "Введите ключ премиум-подписки");
      return;
    }
    setBusyAction("activating");
    try {
      const next = await invoke<PremiumSubscriptionState>("premium_activate", {
        apiUrl: DEFAULT_PREMIUM_API_URL,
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

  useEffect(() => {
    if (!qrModalSub) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setQrModalSub(null);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [qrModalSub]);

  const handleShowSubscriptionQr = async (
    sub: PremiumSubscriptionEntry,
    isLegacySub: boolean
  ) => {
    if (sub.is_trial) {
      showNotice("info", "QR-код доступен только для платных подписок NeuroVeil Premium");
      return;
    }
    setQrBusySubId(sub.id);
    try {
      const uri = await invoke<string>("premium_get_subscription_qr_uri", {
        subscriptionId: isLegacySub ? null : sub.id,
      });
      const qrDataUrl = await QRCode.toDataURL(uri, {
        width: 260,
        margin: 2,
        color: { dark: "#0f172a", light: "#ffffff" },
      });
      setQrModalSub({
        planName: sub.plan_name || "NeuroVeil Premium",
        keyMasked: sub.key_masked || "NV-PREM-••••",
        devicesLabel: `${sub.used_devices} / ${sub.max_devices || 1}`,
        qrDataUrl,
      });
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setQrBusySubId(null);
    }
  };

  const handleCopyClientId = async (clientId: string, subId: string) => {
    if (!clientId) return;
    try {
      await navigator.clipboard.writeText(clientId);
      setCopiedClientIdFor(subId);
      window.setTimeout(() => {
        setCopiedClientIdFor((cur) => (cur === subId ? null : cur));
      }, 1800);
      showNotice(
        "success",
        "Идентификатор клиента скопирован — передайте его в поддержку при необходимости"
      );
    } catch {
      showNotice("error", "Не удалось скопировать идентификатор клиента");
    }
  };

  const handleDisconnectFromPremium = async () => {
    if (busyAction !== "idle") return;
    setBusyAction("connecting");
    try {
      await onDisconnect();
    } finally {
      setBusyAction("idle");
    }
  };

  const handleConnectPremiumProfile = async (profileId: string, label: string) => {
    if (busyAction !== "idle") return;
    if (status.connected && status.active_profile_id === profileId) {
      await handleDisconnectFromPremium();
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
                : "Активируйте ключ подписки для доступа к быстрым серверам Veil Hybrid и Obscure."}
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
              const clientId = (premium.device_id || "").trim();
              const isLegacySub = isLegacySyntheticSub || !sub.id.startsWith("psub_");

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
                      {!sub.is_trial && (
                        <button
                          type="button"
                          disabled={busyAction !== "idle" || qrBusySubId === sub.id}
                          onClick={() => void handleShowSubscriptionQr(sub, isLegacySub)}
                          className="h-6 px-2 rounded-lg nv-tonal-btn text-[10px] font-semibold text-amber-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                          title="Показать QR-код подписки для подключения другого устройства"
                        >
                          {qrBusySubId === sub.id ? (
                            <RefreshCw className="w-3 h-3 animate-spin" />
                          ) : (
                            <QrCode className="w-3 h-3" />
                          )}
                          <span>QR</span>
                        </button>
                      )}
                      <button
                        type="button"
                        disabled={busyAction !== "idle"}
                        onClick={() => void handleSync(isLegacySub ? undefined : sub.id)}
                        className="h-6 px-2 rounded-lg nv-tonal-btn text-[10px] font-semibold text-cyan-300 flex items-center gap-1 cursor-pointer disabled:opacity-50"
                        title="Обновить эту подписку"
                      >
                        <RefreshCw className={`w-3 h-3 ${isSyncingThis ? "animate-spin" : ""}`} />
                        <span>Обновить</span>
                      </button>
                      <button
                        type="button"
                        disabled={busyAction !== "idle"}
                        onClick={() => void handleLogout(isLegacySub ? undefined : sub.id)}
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
                      {sub.is_trial && sub.status === "active" ? (
                        <>
                          <span className="text-slate-400">Осталось: </span>
                          <b className="font-mono text-cyan-300">
                            {formatTrialCountdown(trialRemainingSec)}
                          </b>
                        </>
                      ) : (
                        <>
                          <span className="text-slate-400">До: </span>
                          <b className="text-emerald-300">{formatExpiryDate(sub.expires_at)}</b>{" "}
                          <span className="text-slate-400 text-[10px]">
                            ({computeLiveDaysLeft(sub.expires_ts, sub.days_left)} д.)
                          </span>
                        </>
                      )}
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

                  {clientId && (
                    <div className="flex items-center justify-between gap-2 px-2 py-1.5 rounded-lg bg-white/[0.03] border border-white/[0.06]">
                      <div className="min-w-0 truncate text-[10.5px]">
                        <span className="text-slate-400">Идентификатор клиента: </span>
                        <code className="font-mono font-bold text-cyan-300 select-text">
                          {clientId}
                        </code>
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleCopyClientId(clientId, sub.id)}
                        className="h-6 px-2 rounded-md nv-tonal-btn text-[10px] font-semibold text-cyan-200 flex items-center gap-1 cursor-pointer shrink-0"
                        title="Скопировать идентификатор клиента для службы поддержки"
                      >
                        {copiedClientIdFor === sub.id ? (
                          <>
                            <Check className="w-3 h-3 text-emerald-400" />
                            <span className="text-emerald-300">Скопировано</span>
                          </>
                        ) : (
                          <>
                            <Copy className="w-3 h-3" />
                            <span>Копировать</span>
                          </>
                        )}
                      </button>
                    </div>
                  )}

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

      {/* Free 2-Hour Trial Card (shown when no active paid subscription) */}
      {!hasPaidActiveSub && (
        <div className="p-4 rounded-2xl nv-vps-card border border-cyan-500/25 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2.5 min-w-0">
              <div className="w-8 h-8 rounded-xl bg-cyan-500/15 flex items-center justify-center text-cyan-300 shrink-0">
                <Clock className="w-4 h-4" />
              </div>
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 flex-wrap">
                  <h3 className="text-xs font-extrabold text-white">
                    Бесплатный доступ — {trialDurationLabel}
                  </h3>
                  <span className="text-[9.5px] px-1.5 py-0.5 rounded-full bg-cyan-500/15 border border-cyan-400/35 text-cyan-200 font-bold uppercase">
                    Free
                  </span>
                </div>
                <p className="text-[10.5px] text-slate-400 leading-snug mt-0.5">
                  {activeTrialSub
                    ? `Пробный режим активен. По истечении времени туннель автоматически отключится.`
                    : premium.trial_used
                    ? "Бесплатный пробный период уже был использован на этом устройстве."
                    : premium.trial_enabled === false
                    ? "Бесплатный пробный режим временно отключён."
                    : `Протестируйте скорость и протоколы Премиум-серверов в течение ${trialDurationLabel} без карты и регистрации (1 раз на устройство).`}
                </p>
              </div>
            </div>

            {activeTrialSub ? (
              <div className="px-3 py-1.5 rounded-xl bg-cyan-500/15 border border-cyan-400/35 text-xs font-mono font-extrabold text-cyan-200 flex items-center gap-1.5 shrink-0">
                <Clock className="w-3.5 h-3.5 text-cyan-300" />
                <span>{formatTrialCountdown(trialRemainingSec)}</span>
              </div>
            ) : !premium.trial_used && premium.trial_enabled !== false ? (
              <button
                type="button"
                disabled={busyAction !== "idle"}
                onClick={() => void handleActivateTrial()}
                className="px-4 py-2 rounded-xl bg-gradient-to-r from-cyan-500 to-teal-500 hover:from-cyan-400 hover:to-teal-400 disabled:opacity-45 text-xs font-extrabold text-slate-950 flex items-center gap-1.5 cursor-pointer shadow-md shadow-cyan-500/20 whitespace-nowrap transition shrink-0"
              >
                {busyAction === "trial" ? (
                  <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Sparkles className="w-3.5 h-3.5" />
                )}
                <span>
                  {busyAction === "trial"
                    ? "Проверка устройства..."
                    : `Попробовать Free (${trialDurationLabel})`}
                </span>
              </button>
            ) : (
              <button
                type="button"
                onClick={handleOpenBuyWithNotice}
                className="px-3.5 py-2 rounded-xl bg-amber-500/18 hover:bg-amber-500/28 border border-amber-400/40 text-xs font-bold text-amber-200 flex items-center gap-1.5 cursor-pointer whitespace-nowrap transition shrink-0"
              >
                <Crown className="w-3.5 h-3.5" />
                <span>Оформить Premium</span>
              </button>
            )}
          </div>
        </div>
      )}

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
            {isMobilePlatform && onScanQr && (
              <button
                type="button"
                disabled={busyAction !== "idle"}
                onClick={onScanQr}
                className="px-4 py-2.5 rounded-xl nv-tonal-btn text-xs font-bold text-amber-300 flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-45 whitespace-nowrap transition"
                title="Активировать подписку по QR-коду с другого устройства"
              >
                <QrCode className="w-4 h-4" />
                <span>Сканировать QR</span>
              </button>
            )}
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
                const isChosenProfileConnected =
                  status.connected &&
                  Boolean(chosenProf) &&
                  status.active_profile_id === chosenProf.id;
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
                        disabled={(!isChosenProfileConnected && (!chosenProf || !srv.online)) || busyAction !== "idle"}
                        onClick={() => {
                          if (isChosenProfileConnected) {
                            void handleDisconnectFromPremium();
                            return;
                          }
                          if (chosenProf) {
                            void handleConnectPremiumProfile(
                              chosenProf.id,
                              `${srv.country_name || srv.name} (${getCompactProtocolName(chosenProf.protocol)})`
                            );
                          }
                        }}
                        className={`h-8 px-3 rounded-xl text-[11px] font-bold flex items-center gap-1.5 cursor-pointer disabled:opacity-40 transition shrink-0 ${
                          isChosenProfileConnected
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
                            : isChosenProfileConnected
                            ? "Отключить"
                            : isConnectedHere
                            ? "Переключить"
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
          onClick={handleOpenBuyWithNotice}
          className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-amber-500 via-yellow-500 to-orange-500 hover:from-amber-400 hover:to-orange-400 text-xs font-extrabold text-slate-950 flex items-center justify-center gap-1.5 cursor-pointer shadow-md shadow-amber-500/20 transition"
        >
          <Crown className="w-4 h-4 text-slate-950" />
          <span>{isActive ? "Оформить или продлить подписку" : "Купить подписку"}</span>
        </button>
      </div>

      {/* Premium Subscription QR Modal */}
      {qrModalSub && (
        <div
          className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-4"
          onClick={() => setQrModalSub(null)}
        >
          <div
            className={`w-full max-w-sm rounded-2xl border shadow-2xl overflow-hidden ${
              isLightTheme
                ? "bg-white border-slate-200 text-slate-900"
                : "bg-[#0d121f] border-amber-400/30 text-white"
            }`}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="px-4 py-3 border-b border-white/10 flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <div className="w-7 h-7 rounded-lg bg-amber-500/18 text-amber-400 flex items-center justify-center shrink-0">
                  <QrCode className="w-4 h-4" />
                </div>
                <div className="min-w-0">
                  <div className="text-xs font-extrabold truncate">QR-код подписки</div>
                  <div className="text-[10.5px] text-slate-400 truncate">{qrModalSub.planName}</div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setQrModalSub(null)}
                className="w-7 h-7 rounded-lg nv-tonal-btn flex items-center justify-center text-slate-400 hover:text-white cursor-pointer shrink-0"
                title="Закрыть"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-5 flex flex-col items-center gap-3.5 text-center">
              <div className="p-3 rounded-2xl bg-white shadow-lg border border-slate-200/80">
                <img
                  src={qrModalSub.qrDataUrl}
                  alt="QR-код подписки NeuroVeil Premium"
                  className="w-52 h-52 block"
                />
              </div>

              <div className="w-full p-2.5 rounded-xl nv-stats-strip text-[11px] space-y-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-slate-400">Ключ:</span>
                  <span className="font-mono font-bold text-amber-300">
                    {qrModalSub.keyMasked}
                  </span>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <span className="text-slate-400">Устройства:</span>
                  <span className="font-semibold text-cyan-300">{qrModalSub.devicesLabel}</span>
                </div>
              </div>

              <p className="text-[11px] text-slate-400 leading-relaxed">
                Откройте NeuroVeil VPN на смартфоне или другом устройстве и отсканируйте этот
                QR-код (кнопка QR в списке ключей или во вкладке Premium), чтобы подключить
                подписку автоматически.
              </p>

              <button
                type="button"
                onClick={() => setQrModalSub(null)}
                className="w-full py-2.5 rounded-xl bg-gradient-to-r from-amber-500 to-orange-500 hover:brightness-110 text-xs font-extrabold text-slate-950 cursor-pointer transition"
              >
                Готово
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
