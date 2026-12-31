import { useCallback, useEffect, useMemo, useState, useRef, lazy, Suspense } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Server,
  Globe,
  Settings,
  Power,
  Download,
  Upload,
  Terminal,
  Trash2,
  Plus,
  Copy,
  Check,
  Activity,
  RefreshCw,
  AlertTriangle,
  Eye,
  EyeOff,
  Zap,
  Lock,
  Wifi,
  CheckCircle2,
  XCircle,
  Sparkles,
  FolderOpen,
  Cpu,
  Search,
  QrCode,
  ScanLine,
  FileDown,
  Key,
  Minus,
  Square,
  X,
  Info,
  Monitor,
  Shield,
  ShieldCheck,
  Edit3,
  Sliders,
  MessageSquare,
  Layers,
  Gamepad2,
  Bookmark,
  ChevronLeft,
  Gauge,
  Crown,
  ChevronRight,
} from "lucide-react";
import appIconLogo from "./assets/app-icon.png";
import nvConnectLogo from "./assets/nv-connect-logo.png";
import { THEMES, resolveThemeId } from "./themes";
import { LOCALES, Language } from "./locales";
import {
  TrafficStatsStrip,
  getLiveTrafficSnapshot,
  publishTrafficSnapshot,
} from "./components/TrafficStatsStrip";
import { LazyErrorBoundary } from "./components/LazyErrorBoundary";

const PrivacyPolicyModal = lazy(() =>
  import("./components/PrivacyPolicyModal").then((m) => ({ default: m.PrivacyPolicyModal }))
);
const AppArchitectureModal = lazy(() =>
  import("./components/AppArchitectureModal").then((m) => ({ default: m.AppArchitectureModal }))
);
const OnboardingTour = lazy(() =>
  import("./components/OnboardingTour").then((m) => ({ default: m.OnboardingTour }))
);
const AboutTab = lazy(() =>
  import("./components/AboutTab").then((m) => ({ default: m.AboutTab }))
);
const LogsPopup = lazy(() =>
  import("./components/LogsPopup").then((m) => ({ default: m.LogsPopup }))
);
const QrPopup = lazy(() =>
  import("./components/QrPopup").then((m) => ({ default: m.QrPopup }))
);
const SpeedtestPopup = lazy(() =>
  import("./components/SpeedtestPopup").then((m) => ({ default: m.SpeedtestPopup }))
);
const PremiumTab = lazy(() =>
  import("./components/PremiumTab").then((m) => ({ default: m.PremiumTab }))
);
const PremiumBuyPopup = lazy(() =>
  import("./components/PremiumTab").then((m) => ({ default: m.PremiumBuyPopup }))
);
const EditProfilePopup = lazy(() =>
  import("./components/EditProfilePopup").then((m) => ({ default: m.EditProfilePopup }))
);
const RoutingRulesPopup = lazy(() =>
  import("./components/RoutingRulesPopup").then((m) => ({ default: m.RoutingRulesPopup }))
);
const VpsAdminPopup = lazy(() =>
  import("./components/VpsAdminPopup").then((m) => ({ default: m.VpsAdminPopup }))
);
const SettingsTab = lazy(() =>
  import("./components/SettingsTab").then((m) => ({ default: m.SettingsTab }))
);
import {
  AppPersistentState,
  AppUpdateInfo,
  AppUpdateProgressEvent,
  DeployResult,
  ExternalVpnReport,
  KillExternalVpnResult,
  GeneratedSshKeyPair,
  PremiumSubscriptionState,
  ProfileKeyVerificationResult,
  ReplaceVpsIpResult,
  RoutingConfig,
  RoutingPreset,
  RunningProcessInfo,
  SpeedTestProgressEvent,
  TelemetryReportResponse,
  VpnProfile,
  VpnStatus,
  WinpkFilterDownloadProgress,
  WinpkFilterStatus,
  VpsAdminState,
  VpsConsoleExecResult,
  VpsContainerInfo,
  VpsCredentials,
  VpsLiveProfileStat,
  VpsLiveProfileTarget,
  VpsMultiProtocolGroup,
  VpsSshKeyInfo,
  VpsSshLoginEntry,
  VpsTrafficFilterCheckResult,
  VpsTrafficFilterConfig,
  VpsTrafficFilterStatus,
} from "./types";
import {
  APP_VERSION,
  APP_BUILD,
  isHydraProtocol,
  isEnigmaKeybookProtocol,
  formatHostPort,
  formatBytes,
  formatTelemetryDuration,
  getRandomInt,
  generateRandomAwg31Params,
  downloadTextFile,
  parseRoutingListText,
} from "./utils/formatters";
import {
  LIGHT_PROTOCOL_COLORS,
  getProtocolMeta,
  getProtocolBadgeStyle,
  getProtocolPowerTheme,
  VPS_DEVICE_PROTOCOLS,
  VpsDeviceProtocolId,
  isProtocolAvailableInContainer,
  POPULAR_RU_ANDROID_PACKAGES,
} from "./utils/protocols";
import { ProtocolBadge } from "./components/ProtocolBadge";

/** Signals Rust to reveal a hidden desktop popup window only after its (lazy) content has mounted & painted. */
function PopupReadySignal({ enabled }: { enabled: boolean }) {
  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    let raf2 = 0;
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        if (!cancelled) {
          void invoke("show_popup_window_ready").catch(() => {});
        }
      });
    });
    return () => {
      cancelled = true;
      cancelAnimationFrame(raf1);
      if (raf2) cancelAnimationFrame(raf2);
    };
  }, [enabled]);
  return null;
}

export default function App() {
  const [activeTab, setActiveTab] = useState<
    "dashboard" | "premium" | "vps" | "profiles" | "routing" | "settings" | "about"
  >("dashboard");
  const [settingsCategory, setSettingsCategory] = useState<
    "all" | "network" | "security" | "system" | "appearance" | "core"
  >("all");
  const [sidebarExpanded, setSidebarExpanded] = useState<boolean>(() => {
    try {
      return (
        typeof navigator !== "undefined" &&
        !/android/i.test(navigator.userAgent || "") &&
        localStorage.getItem("neuroveil_sidebar_expanded") === "1"
      );
    } catch {
      return false;
    }
  });
  const [sidebarMounted, setSidebarMounted] = useState<boolean>(() => {
    try {
      return (
        typeof navigator !== "undefined" &&
        !/android/i.test(navigator.userAgent || "") &&
        localStorage.getItem("neuroveil_sidebar_expanded") === "1"
      );
    } catch {
      return false;
    }
  });
  const sidebarAnimGenRef = useRef(0);

  const handleToggleSidebar = async () => {
    const next = !sidebarExpanded;
    const gen = ++sidebarAnimGenRef.current;
    try {
      localStorage.setItem("neuroveil_sidebar_expanded", next ? "1" : "0");
    } catch {}
    if (next) {
      setSidebarMounted(true);
      requestAnimationFrame(() => {
        if (sidebarAnimGenRef.current === gen) {
          setSidebarExpanded(true);
        }
      });
      if (!isMobilePlatformRef.current) {
        try {
          await invoke("set_sidebar_expanded", { expanded: true });
        } catch {}
      }
    } else {
      setSidebarExpanded(false);
      if (!isMobilePlatformRef.current) {
        try {
          await invoke("set_sidebar_expanded", { expanded: false });
        } catch {}
      }
      if (sidebarAnimGenRef.current === gen) {
        setSidebarMounted(false);
      }
    }
  };

  const [premiumState, setPremiumState] = useState<PremiumSubscriptionState>({
    api_url: "https://api.neuroveil.net",
    key_masked: "",
    device_id: "",
    status: "none",
    plan_name: "",
    expires_at: "",
    expires_ts: 0,
    days_left: 0,
    max_devices: 0,
    used_devices: 0,
    devices: [],
    last_sync_at: "",
    purchase_url: "https://neuroveil.net",
    support_url: "https://neuroveil.net",
    announcement: "",
    catalog_version: 0,
    plans: [],
    servers: [],
    safe_profiles: [],
  });

  const [popupParams, setPopupParams] = useState<{
    mode: string | null;
    profileId: string | null;
    submode: string | null;
    nonce?: number;
  }>(() => {
    const sp = new URLSearchParams(window.location.search);
    return {
      mode: sp.get("popup"),
      profileId: sp.get("profileId"),
      submode: sp.get("submode"),
      nonce: 0,
    };
  });
  const initialDesktopPopupModeRef = useRef<string | null>(
    new URLSearchParams(window.location.search).get("popup")
  );
  const popupMode = popupParams.mode;
  const popupParamsRef = useRef(popupParams);
  useEffect(() => {
    popupParamsRef.current = popupParams;
  }, [popupParams]);
  const loadedQrKeyRef = useRef<string | null>(null);
  const qrLoadGenRef = useRef(0);
  const loadedEditKeyRef = useRef<string | null>(null);
  const routingLoadedForPidRef = useRef<string | null>(null);

  const initialIsAndroid =
    typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);
  const [isMobilePlatform, setIsMobilePlatform] = useState<boolean>(initialIsAndroid);
  const isMobilePlatformRef = useRef<boolean>(initialIsAndroid);
  const [batteryOptIgnored, setBatteryOptIgnored] = useState<boolean>(true);
  const [batteryBannerDismissed, setBatteryBannerDismissed] = useState<boolean>(false);
  const mobilePopupStackRef = useRef<
    { mode: string; profileId: string | null; submode: string | null; nonce?: number }[]
  >([]);
  const suppressNextPopStateRef = useRef<number>(0);
  const importingUriRef = useRef<boolean>(false);
  const [importingUri, setImportingUri] = useState<boolean>(false);
  const deletingProfileIdsRef = useRef<Set<string>>(new Set());

  const openPopupWindow = useCallback(async (
    mode: string,
    profileId?: string | null,
    submode?: string | null
  ) => {
    if (isMobilePlatformRef.current) {
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      if (mode === "qr") {
        qrLoadGenRef.current += 1;
        setQrModalProfile(null);
        setQrDataUrl("");
      }
      if (mode === "routing_rules") {
        routingLoadedForPidRef.current = null;
        loadedPresetDraftKeyRef.current = null;
      }
      const entry = {
        mode,
        profileId: profileId ?? null,
        submode: submode ?? null,
        nonce: Date.now(),
      };
      mobilePopupStackRef.current = [...mobilePopupStackRef.current, entry];
      setPopupParams(entry);
      try {
        window.history.pushState(
          { neuroveilPopup: mode, depth: mobilePopupStackRef.current.length },
          ""
        );
      } catch {}
      return;
    }
    await invoke("open_popup_window", {
      mode,
      profileId: profileId ?? null,
      submode: submode ?? null,
    });
  }, []);

  const handleOpenLogsPopup = useCallback(() => {
    void openPopupWindow("logs");
  }, [openPopupWindow]);

  const latestCoreLogsRef = useRef<string[]>([]);
  const latestCoreLogSeqRef = useRef<number>(0);

  const restoreRoutingDraftToLiveRef = useRef<() => void>(() => {});
  const closePopupWindow = async (skipDraftRestore = false) => {
    if (deferredMobileRoutingReloadRef.current) {
      deferredMobileRoutingReloadRef.current = false;
      await syncRoutingRef.current(buildCurrentRoutingObjectRef.current(), false);
    }
    if (isMobilePlatformRef.current) {
      const closing = mobilePopupStackRef.current[mobilePopupStackRef.current.length - 1];
      if (closing?.mode === "routing_rules" && !skipDraftRestore) {
        restoreRoutingDraftToLiveRef.current();
      }
      if (closing?.mode === "qr") {
        qrLoadGenRef.current += 1;
        setQrModalProfile(null);
        setQrDataUrl("");
      }
      const nextStack = mobilePopupStackRef.current.slice(0, -1);
      mobilePopupStackRef.current = nextStack;
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      const top =
        nextStack.length > 0
          ? nextStack[nextStack.length - 1]
          : { mode: null, profileId: null, submode: null };
      setPopupParams(top);
      try {
        if (window.history.state && window.history.state.neuroveilPopup) {
          suppressNextPopStateRef.current += 1;
          window.history.back();
        }
      } catch {
        suppressNextPopStateRef.current = Math.max(0, suppressNextPopStateRef.current - 1);
      }
      return;
    }
    await invoke("app_close");
  };

  // Connection Speedtest & Diagnostics Modal State
  const [speedTestRunning, setSpeedTestRunning] = useState(false);
  const [speedTestUseVpn, setSpeedTestUseVpn] = useState(true);
  const [speedTestData, setSpeedTestData] = useState<SpeedTestProgressEvent | null>(null);
  const [speedTestError, setSpeedTestError] = useState<string | null>(null);
  const [speedTestCopied, setSpeedTestCopied] = useState(false);
  const [speedTestSubTab, setSpeedTestSubTab] = useState<"test" | "analytics">("test");
  const [telemetryReport, setTelemetryReport] = useState<TelemetryReportResponse | null>(null);
  const [telemetryLoading, setTelemetryLoading] = useState(false);
  const [telemetryCopied, setTelemetryCopied] = useState(false);
  const [telemetryClearConfirm, setTelemetryClearConfirm] = useState(false);
  const [telemetryExportMsg, setTelemetryExportMsg] = useState<string | null>(null);
  const speedTestGenRef = useRef(0);
  const speedTestRunningRef = useRef(false);
  const mountedRef = useRef(true);
  const vpsCredsHydratedRef = useRef(false);
  const toggleBusyRef = useRef(false);
  const deferredMobileRoutingReloadRef = useRef(false);

  const [confirmDeletePresetId, setConfirmDeletePresetId] = useState<string | null>(null);
  const confirmDeletePresetTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Visual Theme State
  const [systemPrefersLight, setSystemPrefersLight] = useState<boolean>(() => {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(prefers-color-scheme: light)").matches;
  });
  const [mobileAutoTheme, setMobileAutoTheme] = useState<boolean>(() => {
    const saved = localStorage.getItem("neuroveil_theme_auto");
    if (saved === "1") return true;
    if (saved === "0") return false;
    return initialIsAndroid;
  });
  const [currentThemeId, setCurrentThemeId] = useState<string>(() => {
    return resolveThemeId(
      localStorage.getItem("neuroveil_theme") || localStorage.getItem("aegis_theme")
    );
  });

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const onChange = (e: MediaQueryListEvent) => setSystemPrefersLight(e.matches);
    setSystemPrefersLight(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const effectiveThemeId = isMobilePlatform
    ? mobileAutoTheme
      ? systemPrefersLight
        ? "alabaster_azure"
        : "amoled_black"
      : currentThemeId === "alabaster_azure"
      ? "alabaster_azure"
      : "amoled_black"
    : currentThemeId;
  const currentTheme = THEMES.find((t) => t.id === effectiveThemeId) || THEMES[0];

  const [windowFocused, setWindowFocused] = useState<boolean>(() =>
    typeof document !== "undefined" ? document.hasFocus() : true
  );

  useEffect(() => {
    if (isMobilePlatform) return;
    const onFocus = () => setWindowFocused(true);
    const onBlur = () => setWindowFocused(false);
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
    };
  }, [isMobilePlatform]);

  useEffect(() => {
    if (isMobilePlatform || initialDesktopPopupModeRef.current) return;
    const isAcrylic = Boolean(currentTheme?.isAcrylic);
    const hex = (currentTheme?.vars?.bgApp || "#090d16").trim();
    const m = /^#([0-9a-f]{6})$/i.exec(hex);
    const v = m ? parseInt(m[1], 16) : 0x090d16;
    void invoke("set_window_bg_color", {
      r: (v >> 16) & 255,
      g: (v >> 8) & 255,
      b: v & 255,
      acrylic: isAcrylic,
    }).catch(() => {});
  }, [currentThemeId, currentTheme, isMobilePlatform]);

  // Language & System Settings State
  const [language, setLanguage] = useState<Language>(() => {
    return (
      (localStorage.getItem("neuroveil_lang") as Language) ||
      (localStorage.getItem("aegis_lang") as Language) ||
      "ru"
    );
  });
  const t = LOCALES[language] || LOCALES.ru;

  const [autostart, setAutostart] = useState(false);
  const [startMinimized, setStartMinimized] = useState(false);
  const [closeToTray, setCloseToTray] = useState(true);
  const [autoConnect, setAutoConnect] = useState(false);
  const [killExternalVpnOnConnect, setKillExternalVpnOnConnect] = useState(true);
  const [autoCheckUpdates, setAutoCheckUpdates] = useState(true);
  const [autoInstallUpdates, setAutoInstallUpdates] = useState(false);
  const [windowScale, setWindowScale] = useState<number>(1.0);
  const [showPrivacyPolicy, setShowPrivacyPolicy] = useState<boolean>(false);
  const [privacyPolicyLang, setPrivacyPolicyLang] = useState<"ru" | "en">("ru");
  const [showArchitectureDoc, setShowArchitectureDoc] = useState<boolean>(false);
  const [architectureDocLang, setArchitectureDocLang] = useState<"ru" | "en">("ru");
  const [showOnboardingTour, setShowOnboardingTour] = useState<boolean>(false);
  const [tourReturnTab, setTourReturnTab] = useState<"dashboard" | "about">("about");
  const [showWelcomeOverlay, setShowWelcomeOverlay] = useState<boolean>(() => {
    if (popupMode) return false;
    try {
      return localStorage.getItem("neuroveil_welcome_seen_v1") !== "1";
    } catch {
      return false;
    }
  });

  const dismissWelcomeOverlay = (startTour: boolean) => {
    try {
      localStorage.setItem("neuroveil_welcome_seen_v1", "1");
    } catch {
      // ignore storage errors
    }
    setShowWelcomeOverlay(false);
    if (startTour) {
      setTourReturnTab("dashboard");
      setActiveTab("dashboard");
      setShowOnboardingTour(true);
    }
  };

  useEffect(() => {
    if (!showWelcomeOverlay) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        dismissWelcomeOverlay(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [showWelcomeOverlay]);

  const handleSetWindowScale = async (nextScale: number) => {
    const clamped = Math.round(Math.max(0.65, Math.min(1.25, nextScale)) * 100) / 100;
    setWindowScale(clamped);
    try {
      const applied = await invoke<number>("set_window_scale", { scale: clamped });
      setWindowScale(applied);
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleUpdateSystemSettings = async (
    updates: Partial<{
      autostart: boolean;
      startMinimized: boolean;
      closeToTray: boolean;
      autoConnect: boolean;
      killExternalVpnOnConnect: boolean;
      autoCheckUpdates: boolean;
      autoInstallUpdates: boolean;
      language: Language;
    }>
  ) => {
    const newAutostart = updates.autostart !== undefined ? updates.autostart : autostart;
    const newStartMin =
      updates.startMinimized !== undefined ? updates.startMinimized : startMinimized;
    const newCloseTray =
      updates.closeToTray !== undefined ? updates.closeToTray : closeToTray;
    const newAutoConn =
      updates.autoConnect !== undefined ? updates.autoConnect : autoConnect;
    const newKillExtVpn =
      updates.killExternalVpnOnConnect !== undefined
        ? updates.killExternalVpnOnConnect
        : killExternalVpnOnConnect;
    const newAutoCheckUpdates =
      updates.autoCheckUpdates !== undefined ? updates.autoCheckUpdates : autoCheckUpdates;
    const newAutoInstallUpdates =
      updates.autoInstallUpdates !== undefined ? updates.autoInstallUpdates : autoInstallUpdates;
    const newLang = updates.language !== undefined ? updates.language : language;

    const prevSnapshot = {
      autostart,
      startMinimized,
      closeToTray,
      autoConnect,
      killExternalVpnOnConnect,
      autoCheckUpdates,
      autoInstallUpdates,
      language,
    };

    if (updates.autostart !== undefined) setAutostart(newAutostart);
    if (updates.startMinimized !== undefined) setStartMinimized(newStartMin);
    if (updates.closeToTray !== undefined) setCloseToTray(newCloseTray);
    if (updates.autoConnect !== undefined) setAutoConnect(newAutoConn);
    if (updates.killExternalVpnOnConnect !== undefined) {
      setKillExternalVpnOnConnect(newKillExtVpn);
    }
    if (updates.autoCheckUpdates !== undefined) setAutoCheckUpdates(newAutoCheckUpdates);
    if (updates.autoInstallUpdates !== undefined) setAutoInstallUpdates(newAutoInstallUpdates);
    if (updates.language !== undefined) {
      setLanguage(newLang);
      localStorage.setItem("neuroveil_lang", newLang);
      invoke("emit_window_event", { event: "ui-prefs-updated", payload: {} }).catch(() => {});
    }

    try {
      await invoke("save_system_settings", {
        autostart: newAutostart,
        startMinimized: newStartMin,
        closeToTray: newCloseTray,
        autoConnect: newAutoConn,
        killExternalVpnOnConnect: newKillExtVpn,
        autoCheckUpdates: newAutoCheckUpdates,
        autoInstallUpdates: newAutoInstallUpdates,
        language: newLang,
      });
      showNotice(
        "success",
        newLang === "ru" ? "Настройки успешно сохранены!" : "Settings saved successfully!"
      );
    } catch (err: any) {
      // Rollback optimistic state if backend save failed (e.g. Task Scheduler autostart permission error)
      setAutostart(prevSnapshot.autostart);
      setStartMinimized(prevSnapshot.startMinimized);
      setCloseToTray(prevSnapshot.closeToTray);
      setAutoConnect(prevSnapshot.autoConnect);
      setKillExternalVpnOnConnect(prevSnapshot.killExternalVpnOnConnect);
      setAutoCheckUpdates(prevSnapshot.autoCheckUpdates);
      setAutoInstallUpdates(prevSnapshot.autoInstallUpdates);
      if (updates.language !== undefined) {
        setLanguage(prevSnapshot.language);
        localStorage.setItem("neuroveil_lang", prevSnapshot.language);
      }
      showNotice("error", String(err));
    }
  };

  const handleSelectTheme = (themeId: string) => {
    if (themeId === "auto" && isMobilePlatform) {
      setMobileAutoTheme(true);
      localStorage.setItem("neuroveil_theme_auto", "1");
      const nextName = systemPrefersLight ? "Alabaster Azure" : "Pure AMOLED Black";
      showNotice(
        "success",
        language === "en"
          ? `System theme enabled (${nextName})`
          : `Автовыбор темы включён (${nextName})`
      );
      return;
    }
    const resolved =
      isMobilePlatform && themeId === "crystal_acrylic"
        ? systemPrefersLight
          ? "alabaster_azure"
          : "amoled_black"
        : resolveThemeId(themeId);
    if (isMobilePlatform) {
      setMobileAutoTheme(false);
      localStorage.setItem("neuroveil_theme_auto", "0");
    }
    setCurrentThemeId(resolved);
    localStorage.setItem("neuroveil_theme", resolved);
    invoke("emit_window_event", { event: "ui-prefs-updated", payload: {} }).catch(() => {});
    const themeName = THEMES.find((t) => t.id === resolved)?.name || resolved;
    showNotice("success", `Тема «${themeName}» успешно применена!`);
  };

  const isLightTheme = Boolean(currentTheme.isLight);

  const cssVarsStyle = {
    "--bg-app": currentTheme.vars.bgApp,
    "--bg-sidebar": currentTheme.vars.bgSidebar,
    "--bg-card": currentTheme.vars.bgCard,
    "--bg-card-alt": currentTheme.vars.bgCardAlt,
    "--bg-input": currentTheme.vars.bgInput,
    "--border-card": currentTheme.vars.borderCard,
    "--color-accent": currentTheme.vars.colorAccent,
    "--color-accent-border": currentTheme.vars.colorAccentBorder,
    "--color-accent-bg": currentTheme.vars.colorAccentBg,
    "--color-accent-glow": currentTheme.vars.colorAccentGlow,
    "--btn-grad-from": currentTheme.vars.btnGradFrom,
    "--btn-grad-to": currentTheme.vars.btnGradTo,
    "--btn-grad-from-hover": currentTheme.vars.btnGradFromHover,
    "--btn-grad-to-hover": currentTheme.vars.btnGradToHover,
    "--nav-grad-from": currentTheme.vars.navGradFrom,
    "--nav-grad-to": currentTheme.vars.navGradTo,
  } as React.CSSProperties;

  const handleMouseDownDrag = (e: React.MouseEvent) => {
    if (e.button === 0) {
      invoke("app_start_dragging").catch(() => {});
    }
  };

  const handleDoubleClickMaximize = () => {
    invoke("app_toggle_maximize").catch(() => {});
  };

  // Persistent & runtime state
  const [profiles, setProfiles] = useState<VpnProfile[]>([]);
  const [selectedProfileId, setSelectedProfileId] = useState<string>("");
  const [routing, setRouting] = useState<RoutingConfig>({
    mode: "tun",
    split_tunneling: true,
    bypass_ru: true,
    bypass_lan: true,
    default_outbound: "proxy",
    direct_domains: [".ru", ".su", ".xn--p1ai", "yandex.ru", "vk.com", "gosuslugi.ru"],
    proxy_domains: ["youtube.com", "googlevideo.com", "discord.com", "openai.com"],
    direct_processes: [],
    remote_dns: "https://1.1.1.1/dns-query",
    direct_dns: "77.88.8.8",
    local_mixed_port: 2080,
    clash_api_port: 9090,
    tun_stack: "mixed",
    tun_mtu: 1500,
    udp_timeout_secs: 1200,
  });

  const [status, setStatus] = useState<VpnStatus>({
    connected: false,
    active_profile_id: null,
    active_profile_name: null,
    active_protocol: null,
    mode: "tun",
    split_tunneling: true,
    up_bytes: 0,
    down_bytes: 0,
    up_speed: 0,
    down_speed: 0,
    singbox_installed: false,
    singbox_version: "Проверка...",
    singbox_path: "",
    logs: [],
    is_handshaking: false,
    handshake_status: null,
    is_connecting: false,
  });
  const prevConnectingStatusRef = useRef<boolean>(false);
  const lastStatusLogsLenRef = useRef<number>(0);

  // VPS Auto-Deploy state
  const [vpsCreds, setVpsCreds] = useState<VpsCredentials>(() => {
    const autoAwgPort = getRandomInt(21000, 55000);
    const r31 = generateRandomAwg31Params();
    return {
      host: "",
      ssh_port: 22,
      username: "root",
      password: "",
      vless_port: 443,
      hy2_port: 8443,
      tuic_port: 9443,
      ss_port: 8388,
      ss_method: "2022-blake3-aes-128-gcm",
      sni: "www.bing.com",
      reality_sni: "www.microsoft.com",
      deploy_vless: true,
      deploy_hy2: true,
      deploy_tuic: false,
      deploy_ss: false,
      deploy_awg: true,
      deploy_awg_quic: false,
      deploy_awg_vless: true,
      deploy_awg2: false,
      deploy_wg: false,
      wg_port: 51820,
      deploy_enigma: false,
      deploy_hydra: true,
      hydra_port: 2053,
      hydra_sni: "www.microsoft.com",
      hydra_relay_url: "",
      deploy_veil: true,
      veil_port: 2083,
      veil_sni: "www.microsoft.com",
      veil_domain: "",
      veil_facade_url: "",
      veil_quic_obfs: true,
      deploy_obscure: true,
      obscure_port: 2087,
      obscure_sni: "www.microsoft.com",
      obscure_mode: "h2",
      obscure_relay_url: "",
      use_ipv6: false,
      ipv6_host: "",
      enable_ipv6_tunnel: true,
      enable_ufw: true,
      block_ru_on_vps: false,
      ssh_auth_mode: "password",
      ssh_private_key: "",
      ssh_key_passphrase: "",
      setup_ssh_key_on_deploy: false,
      disable_ssh_password_auth: false,
      deploy_ssh: false,
      deploy_shadowtls: false,
      shadowtls_port: 8443,
      shadowtls_sni: "www.microsoft.com",
      deploy_vless_ws: false,
      vless_ws_port: 2096,
      cdn_domain: "",
      deploy_webrtc: false,
      webrtc_port: 3478,
      awg_port: autoAwgPort,
      awg_hop_ports: "20000:65000",
      ...r31,
      enable_salamander: false,
      enable_port_hopping: true,
      ssh_proxy: "",
    };
  });
  const [showVpsPassword, setShowVpsPassword] = useState(false);
  const [mainCheckStatus, setMainCheckStatus] = useState<{
    busy: boolean;
    result?: string;
    error?: string;
  }>({ busy: false });
  const [vpsLogs, setVpsLogs] = useState<string[]>([
    "[Система] Введите IP (IPv4 / IPv6 / домен), логин и пароль от вашего VPS (Ubuntu / Debian / CentOS) для автоматической установки или очистки.",
  ]);
  const [vpsBusy, setVpsBusy] = useState<"idle" | "testing" | "deploying" | "cleaning">("idle");
  const [isVpsAdmin, setIsVpsAdmin] = useState(false);
  const [adminLoginLoading, setAdminLoginLoading] = useState(false);
  const [vpsContainers, setVpsContainers] = useState<VpsContainerInfo[]>([]);
  const [vpsMultiGroups, setVpsMultiGroups] = useState<VpsMultiProtocolGroup[]>([]);
  const [vpsDetectedIpv4, setVpsDetectedIpv4] = useState<string | null>(null);
  const [vpsDetectedIpv6, setVpsDetectedIpv6] = useState<string | null>(null);
  const [showReplaceIpPanel, setShowReplaceIpPanel] = useState(false);
  const [replaceOldIp, setReplaceOldIp] = useState("");
  const [replaceNewIp, setReplaceNewIp] = useState("");
  const [replaceIpBusy, setReplaceIpBusy] = useState(false);
  const [replaceIpResult, setReplaceIpResult] = useState<ReplaceVpsIpResult | null>(null);
  const [newKeyUseIpv6, setNewKeyUseIpv6] = useState(false);
  const [newKeyIpv6Host, setNewKeyIpv6Host] = useState("");
  const [expandedMultiGroupIds, setExpandedMultiGroupIds] = useState<string[]>([]);
  const [copiedMultiId, setCopiedMultiId] = useState<string | null>(null);
  const [deletingMultiGroupId, setDeletingMultiGroupId] = useState<string | null>(null);
  const [vpsAdminView, setVpsAdminView] = useState<
    "containers" | "container_keys" | "new_key" | "traffic_filter"
  >("containers");
  const [selectedAdminContainerId, setSelectedAdminContainerId] = useState<string>("");
  const [vpsLiveMonitor, setVpsLiveMonitor] = useState<boolean>(false);
  const [vpsLiveTicking, setVpsLiveTicking] = useState<boolean>(false);
  const [vpsRefreshDeltaBps, setVpsRefreshDeltaBps] = useState<Record<string, number>>({});
  const prevVpsTrafficRef = useRef<Record<string, { total: number; ts: number }>>({});
  const vpsAdminRefreshInFlightRef = useRef<boolean>(false);
  const vpsLivePollInFlightRef = useRef<boolean>(false);
  const vpsCredsRef = useRef<VpsCredentials>(vpsCreds);
  const syncedServerProfilesRef = useRef<VpnProfile[]>([]);
  const [showVpsConsolePanel, setShowVpsConsolePanel] = useState(false);
  const [vpsConsoleCwd, setVpsConsoleCwd] = useState<string>("~");
  const [vpsConsoleInput, setVpsConsoleInput] = useState<string>("");
  const [vpsConsoleBusy, setVpsConsoleBusy] = useState<boolean>(false);
  const [vpsConsoleEntries, setVpsConsoleEntries] = useState<
    Array<{
      id: string;
      command: string;
      cwd: string;
      stdout: string;
      exitCode: number;
      error?: string;
      time: string;
    }>
  >([]);
  const [vpsConsoleHistory, setVpsConsoleHistory] = useState<string[]>([]);
  const [vpsConsoleHistoryIdx, setVpsConsoleHistoryIdx] = useState<number>(-1);
  const vpsConsoleEndRef = useRef<HTMLDivElement | null>(null);
  const [containerBusyId, setContainerBusyId] = useState<string | null>(null);
  const [confirmDeleteContainerId, setConfirmDeleteContainerId] = useState<string | null>(null);
  const [vpsAntiSleepEnabled, setVpsAntiSleepEnabled] = useState(false);
  const [vpsAntiSleepBusy, setVpsAntiSleepBusy] = useState(false);
  const [vpsUfwEnabled, setVpsUfwEnabled] = useState(false);
  const [vpsUfwBusy, setVpsUfwBusy] = useState(false);
  const [vpsBlockRuEnabled, setVpsBlockRuEnabled] = useState(false);
  const [vpsFilterStatus, setVpsFilterStatus] = useState<VpsTrafficFilterStatus | null>(null);
  const [vpsFilterDraft, setVpsFilterDraft] = useState<VpsTrafficFilterConfig>({
    enabled: false,
    enable_kernel_ipset: true,
    enable_geoip: true,
    enable_domains: true,
    allow_domains: [],
    allow_ips: [],
    custom_block_domains: [],
    custom_block_ips: [],
  });
  const [vpsFilterAllowDomainsText, setVpsFilterAllowDomainsText] = useState("");
  const [vpsFilterAllowIpsText, setVpsFilterAllowIpsText] = useState("");
  const [vpsFilterBlockDomainsText, setVpsFilterBlockDomainsText] = useState("");
  const [vpsFilterBlockIpsText, setVpsFilterBlockIpsText] = useState("");
  const [vpsFilterLoading, setVpsFilterLoading] = useState(false);
  const [vpsFilterApplying, setVpsFilterApplying] = useState(false);
  const [vpsFilterUpdatingZones, setVpsFilterUpdatingZones] = useState(false);
  const [vpsFilterCheckInput, setVpsFilterCheckInput] = useState("");
  const [vpsFilterCheckBusy, setVpsFilterCheckBusy] = useState(false);
  const [vpsFilterCheckResult, setVpsFilterCheckResult] =
    useState<VpsTrafficFilterCheckResult | null>(null);
  const [showSshKeysPanel, setShowSshKeysPanel] = useState(false);
  const [vpsSshPasswordAuthEnabled, setVpsSshPasswordAuthEnabled] = useState(true);
  const [vpsSshAuthorizedKeys, setVpsSshAuthorizedKeys] = useState<VpsSshKeyInfo[]>([]);
  const [vpsQemuAgentActive, setVpsQemuAgentActive] = useState<boolean | null>(null);
  const [vpsQemuAgentBusy, setVpsQemuAgentBusy] = useState(false);
  const [vpsFormatting, setVpsFormatting] = useState(false);
  const [vpsSshRecentLogins, setVpsSshRecentLogins] = useState<VpsSshLoginEntry[]>([]);
  const [vpsSshSecurityWarnings, setVpsSshSecurityWarnings] = useState<string[]>([]);
  const [keyVerifyBusy, setKeyVerifyBusy] = useState(false);
  const [keyVerifyResult, setKeyVerifyResult] = useState<ProfileKeyVerificationResult | null>(null);
  const [externalVpn, setExternalVpn] = useState<ExternalVpnReport | null>(null);
  const [externalVpnBusy, setExternalVpnBusy] = useState(false);
  const [dismissedExternalVpnSig, setDismissedExternalVpnSig] = useState<string>("");
  const [vpsSshKeysBusy, setVpsSshKeysBusy] = useState(false);
  const [sshKeyComment, setSshKeyComment] = useState("neuroveil-vpn");
  const [sshKeyGenPassphrase, setSshKeyGenPassphrase] = useState("");
  const [generatedSshKey, setGeneratedSshKey] = useState<GeneratedSshKeyPair | null>(null);
  const [customSshPubKeyInput, setCustomSshPubKeyInput] = useState("");
  const [sshDisablePassOnInstall, setSshDisablePassOnInstall] = useState(false);
  const [showSshPassphrase, setShowSshPassphrase] = useState(false);

  // App Update Center State (GitHub: lllPredatorlll/NeuroVeil-VPN)
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<AppUpdateProgressEvent | null>(null);
  const [updateOverlayMinimized, setUpdateOverlayMinimized] = useState(false);
  const [dismissedUpdateBannerVer, setDismissedUpdateBannerVer] = useState<string | null>(null);
  const [lastUpdateCheck, setLastUpdateCheck] = useState<string | null>(null);
  const checkingUpdateRef = useRef(false);
  const lastNotifiedUpdateVersionRef = useRef<string | null>(null);
  const lastAutoInstalledVersionRef = useRef<string | null>(null);
  const autoInstallUpdatesRef = useRef(false);
  autoInstallUpdatesRef.current = autoInstallUpdates;
  const installingUpdateRef = useRef(false);
  installingUpdateRef.current = installingUpdate;

  const handleCheckUpdate = async (silent = false) => {
    if (checkingUpdateRef.current) return;
    checkingUpdateRef.current = true;
    setCheckingUpdate(true);
    try {
      const info = await invoke<AppUpdateInfo>("check_app_update");
      setUpdateInfo(info);
      setLastUpdateCheck(new Date().toLocaleTimeString("ru-RU"));
      if (info.has_update) {
        if (
          silent &&
          autoInstallUpdatesRef.current &&
          info.download_url &&
          !installingUpdateRef.current &&
          lastAutoInstalledVersionRef.current !== info.latest_version
        ) {
          lastAutoInstalledVersionRef.current = info.latest_version;
          lastNotifiedUpdateVersionRef.current = info.latest_version;
          void handleInstallUpdateRef.current(info);
        } else if (!silent) {
          lastNotifiedUpdateVersionRef.current = info.latest_version;
          showNotice(
            "info",
            `Доступна новая версия NeuroVeil VPN v${info.latest_version} на GitHub!`
          );
        } else if (
          info.latest_version &&
          lastNotifiedUpdateVersionRef.current !== info.latest_version
        ) {
          lastNotifiedUpdateVersionRef.current = info.latest_version;
          showNotice(
            "info",
            `Доступно обновление NeuroVeil VPN v${info.latest_version} — установить можно в разделе «О программе»`
          );
        }
      } else if (!silent) {
        showNotice(
          "success",
          `Проверка завершена: установлена актуальная версия NeuroVeil VPN v${info.current_version} (Build ${APP_BUILD})`
        );
      }
    } catch (err: any) {
      if (!silent) {
        showNotice("error", `Ошибка проверки обновлений: ${String(err)}`);
      }
    } finally {
      checkingUpdateRef.current = false;
      setCheckingUpdate(false);
    }
  };

  const handleCheckUpdateRef = useRef(handleCheckUpdate);
  handleCheckUpdateRef.current = handleCheckUpdate;

  // Автопроверка обновлений: один раз после запуска (с задержкой 4 сек) и далее раз в 3 часа (если включена)
  useEffect(() => {
    if (!autoCheckUpdates) return;
    const isDesktopPopupWindow =
      typeof window !== "undefined" &&
      new URLSearchParams(window.location.search).has("popup");
    if (isDesktopPopupWindow) return;

    const THREE_HOURS_MS = 3 * 60 * 60 * 1000;
    const initialTimer = setTimeout(() => {
      void handleCheckUpdateRef.current(true);
    }, 4000);
    const periodicTimer = setInterval(() => {
      void handleCheckUpdateRef.current(true);
    }, THREE_HOURS_MS);

    return () => {
      clearTimeout(initialTimer);
      clearInterval(periodicTimer);
    };
  }, [autoCheckUpdates]);

  const handleInstallUpdate = async (overrideInfo?: AppUpdateInfo) => {
    const target =
      overrideInfo && typeof overrideInfo === "object" && "latest_version" in overrideInfo
        ? overrideInfo
        : updateInfo;
    if (!target?.download_url) {
      await handleOpenExternalUrl(
        target?.html_url || "https://github.com/lllPredatorlll/NeuroVeil-VPN"
      );
      return;
    }
    setUpdateOverlayMinimized(false);
    setInstallingUpdate(true);
    setUpdateProgress((prev) =>
      prev && prev.stage === "downloading" && prev.downloaded > 0
        ? prev
        : {
            stage: "connecting",
            downloaded: 0,
            total: target.asset_size || 0,
            percent: 0,
            speed_bps: 0,
            version: target.latest_version,
            asset_name: target.asset_name ?? undefined,
          }
    );
    showNotice(
      "info",
      isMobilePlatform
        ? `Загрузка APK обновления NeuroVeil VPN v${target.latest_version}... Загрузка продолжится даже в фоне.`
        : `Загрузка обновления NeuroVeil VPN v${target.latest_version} с GitHub... Приложение перезапустится автоматически.`
    );
    try {
      const res = await invoke<string>("download_and_install_update", {
        downloadUrl: target.download_url,
        assetName: target.asset_name ?? null,
        expectedSize: target.asset_size ?? null,
        version: target.latest_version ?? null,
      });
      setInstallingUpdate(false);
      setUpdateOverlayMinimized(false);
      setUpdateProgress(null);
      if (res) {
        showNotice("success", res);
      }
    } catch (err: any) {
      setInstallingUpdate(false);
      setUpdateOverlayMinimized(false);
      setUpdateProgress(null);
      showNotice("error", `Не удалось установить обновление: ${String(err)}`);
    }
  };

  const handleInstallUpdateRef = useRef(handleInstallUpdate);
  handleInstallUpdateRef.current = handleInstallUpdate;

  const handleInstallDownloadedApk = async () => {
    try {
      const msg = await invoke<string>("install_downloaded_android_update");
      setInstallingUpdate(false);
      setUpdateOverlayMinimized(false);
      setUpdateProgress(null);
      if (msg) showNotice("success", msg);
    } catch (err: any) {
      showNotice("error", `Не удалось открыть установщик APK: ${String(err)}`);
    }
  };

  const handleCancelBackgroundUpdate = async () => {
    try {
      await invoke("cancel_app_update_download");
    } catch {}
    setInstallingUpdate(false);
    setUpdateOverlayMinimized(false);
    setUpdateProgress(null);
    showNotice("info", "Загрузка обновления отменена");
  };

  // На Android: при возврате в приложение / разблокировке экрана синхронизируемся с фоновым сервисом загрузки обновления
  useEffect(() => {
    if (!isMobilePlatform) return;

    let cancelled = false;
    let pollTimer: ReturnType<typeof setInterval> | null = null;

    const stopPoll = () => {
      if (pollTimer !== null) {
        clearInterval(pollTimer);
        pollTimer = null;
      }
    };

    const syncBgUpdate = async () => {
      try {
        const prog = await invoke<AppUpdateProgressEvent | null>("get_app_update_progress");
        if (cancelled) return;
        if (!prog || !prog.stage || prog.stage === "idle") {
          stopPoll();
          return;
        }
        const isActiveStage =
          prog.active === true ||
          prog.stage === "connecting" ||
          prog.stage === "downloading" ||
          prog.stage === "verifying";

        if (isActiveStage) {
          setUpdateProgress(prog);
          setInstallingUpdate(true);
          if (pollTimer === null) {
            pollTimer = setInterval(() => {
              void syncBgUpdate();
            }, 500);
          }
        } else if (prog.stage === "ready") {
          stopPoll();
          setUpdateProgress(prog);
          setInstallingUpdate(true);
          setUpdateOverlayMinimized(false);
        } else if (prog.stage === "installing") {
          stopPoll();
          setInstallingUpdate(false);
          setUpdateOverlayMinimized(false);
          setUpdateProgress(null);
        } else if (prog.stage === "error") {
          stopPoll();
          if (installingUpdateRef.current) {
            setInstallingUpdate(false);
            setUpdateOverlayMinimized(false);
            setUpdateProgress(null);
            if (prog.error) {
              showNotice(
                "error",
                `Ошибка фоновой загрузки: ${prog.error}. Скачанная часть сохранена — можно продолжить загрузку.`
              );
            }
          }
        }
      } catch {}
    };

    void syncBgUpdate();

    const onVisibilityOrFocus = () => {
      if (document.visibilityState === "visible") {
        void syncBgUpdate();
      }
    };
    document.addEventListener("visibilitychange", onVisibilityOrFocus);
    window.addEventListener("focus", onVisibilityOrFocus);

    return () => {
      cancelled = true;
      stopPoll();
      document.removeEventListener("visibilitychange", onVisibilityOrFocus);
      window.removeEventListener("focus", onVisibilityOrFocus);
    };
  }, [isMobilePlatform]);

  const handleOpenExternalUrl = async (url: string) => {
    try {
      await invoke("open_external_url", { url });
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  // UI notifications & helpers
  const [toast, setToast] = useState<{ type: "success" | "error" | "info"; text: string } | null>(
    null
  );
  const [connecting, setConnecting] = useState(false);
  const [disconnecting, setDisconnecting] = useState(false);
  const [reconnectCooldown, setReconnectCooldown] = useState(false);
  const [clockNowSec, setClockNowSec] = useState<number>(() => Math.floor(Date.now() / 1000));
  const lastAutoPremiumSyncMsRef = useRef<number>(0);
  const connectAttemptGenRef = useRef(0);
  const [downloadingCore, setDownloadingCore] = useState(false);
  const [uriInput, setUriInput] = useState("");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [pingingId, setPingingId] = useState<string | null>(null);
  const [showNewProfileForm, setShowNewProfileForm] = useState(false);
  const [newProfile, setNewProfile] = useState<VpnProfile>({
    id: "",
    name: "",
    protocol: "hysteria2",
    server: "",
    port: 8443,
    sni: "www.bing.com",
    insecure: true,
    password: "",
    uuid: "",
    obfs_password: "",
    ss_method: "2022-blake3-aes-128-gcm",
    ss_plugin: "",
    ss_plugin_opts: "",
    tls_fragment: true,
    up_mbps: 100,
    down_mbps: 100,
    uri: "",
  });

  // Textareas & lists for routing rules
  const [directDomainsText, setDirectDomainsText] = useState("");
  const [proxyDomainsText, setProxyDomainsText] = useState("");
  const [directIpsText, setDirectIpsText] = useState("");
  const [proxyIpsText, setProxyIpsText] = useState("");
  const [directProcessesList, setDirectProcessesList] = useState<string[]>([]);
  const [proxyProcessesList, setProxyProcessesList] = useState<string[]>([]);
  const directProcessesListRef = useRef<string[]>(directProcessesList);
  directProcessesListRef.current = directProcessesList;
  const proxyProcessesListRef = useRef<string[]>(proxyProcessesList);
  proxyProcessesListRef.current = proxyProcessesList;
  const [manualDirectProcInput, setManualDirectProcInput] = useState("");
  const [manualProxyProcInput, setManualProxyProcInput] = useState("");

  // Process picker state (inside popupMode === "processes")
  const [runningProcs, setRunningProcs] = useState<RunningProcessInfo[]>([]);
  const [loadingProcs, setLoadingProcs] = useState(false);
  const [procSearch, setProcSearch] = useState("");

  // Device Manager & QR Popup state
  const [syncedServerProfiles, setSyncedServerProfiles] = useState<VpnProfile[]>([]);
  const [deviceNameInput, setDeviceNameInput] = useState("");
  const [selectedDeviceProtocols, setSelectedDeviceProtocols] = useState<VpsDeviceProtocolId[]>([
    "vless",
    "amneziawg",
  ]);
  const [lastCreatedKeys, setLastCreatedKeys] = useState<{
    created: VpnProfile[];
    skipped: string[];
  } | null>(null);
  const [creatingDevice, setCreatingDevice] = useState(false);
  const [qrModalProfile, setQrModalProfile] = useState<VpnProfile | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string>("");
  const [routingProfileId, setRoutingProfileId] = useState<string>("");
  const [probingAwgId, setProbingAwgId] = useState<string | null>(null);

  // Routing Presets state
  const [routingPresets, setRoutingPresets] = useState<RoutingPreset[]>([]);
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [presetDraftName, setPresetDraftName] = useState("");
  const [presetNameError, setPresetNameError] = useState(false);
  const [savingPresetDraft, setSavingPresetDraft] = useState(false);
  const savingPresetDraftRef = useRef(false);
  const presetNameInputRef = useRef<HTMLInputElement | null>(null);
  const loadedPresetDraftKeyRef = useRef<string | null>(null);
  const [isApplyingPreset, setIsApplyingPreset] = useState(false);

  // Backup & Factory Reset state
  const [backupBusy, setBackupBusy] = useState<"idle" | "export" | "import">("idle");
  const [resetBusy, setResetBusy] = useState(false);
  const [confirmFactoryReset, setConfirmFactoryReset] = useState(false);

  const handleExportBackup = async () => {
    setBackupBusy("export");
    try {
      const uiPrefs = {
        theme: currentThemeId,
        language,
      };
      const savedPath = await invoke<string | null>("export_backup_file", {
        uiPrefs,
      });
      if (savedPath) {
        const fileName = savedPath.split(/[\\/]/).pop() || savedPath;
        showNotice("success", `Резервная копия сохранена: ${fileName}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBackupBusy("idle");
    }
  };

  const handleImportBackup = async () => {
    setBackupBusy("import");
    try {
      const res = await invoke<{
        path: string;
        state: AppPersistentState;
        ui_prefs?: { theme?: string; language?: string; window_opacity?: number };
      } | null>("import_backup_file");

      if (!res) return;

      const restored = res.state;
      setProfiles(restored.profiles || []);
      const nextPid =
        restored.selected_profile_id ||
        (restored.profiles?.length ? restored.profiles[0].id : "");
      setSelectedProfileId(nextPid);
      setRoutingProfileId(nextPid);

      const nextRouting = restored.routing;
      if (nextRouting) {
        setRouting(nextRouting);
        setDirectDomainsText((nextRouting.direct_domains || []).join("\n"));
        setProxyDomainsText((nextRouting.proxy_domains || []).join("\n"));
        setDirectIpsText((nextRouting.direct_ips || []).join("\n"));
        setProxyIpsText((nextRouting.proxy_ips || []).join("\n"));
        setDirectProcessesList(nextRouting.direct_processes || []);
        setProxyProcessesList(nextRouting.proxy_processes || []);
      }

      if (restored.routing_presets) setRoutingPresets(restored.routing_presets);
      setActivePresetId(restored.active_preset_id || null);
      if (restored.autostart !== undefined) setAutostart(restored.autostart);
      if (restored.start_minimized !== undefined) setStartMinimized(restored.start_minimized);
      if (restored.close_to_tray !== undefined) setCloseToTray(restored.close_to_tray);
      if (restored.auto_connect !== undefined) setAutoConnect(restored.auto_connect);
      if (restored.kill_external_vpn_on_connect !== undefined) {
        setKillExternalVpnOnConnect(restored.kill_external_vpn_on_connect);
      }
      if (restored.auto_check_updates !== undefined) {
        setAutoCheckUpdates(restored.auto_check_updates);
      }
      if (restored.auto_install_updates !== undefined) {
        setAutoInstallUpdates(restored.auto_install_updates);
      }
      if (typeof restored.window_scale === "number" && Number.isFinite(restored.window_scale)) {
        const clampedScale = Math.max(0.65, Math.min(1.25, restored.window_scale));
        setWindowScale(clampedScale);
        invoke("set_window_scale", { scale: clampedScale }).catch(() => {});
      }
      if (!isMobilePlatformRef.current && typeof restored.sidebar_expanded === "boolean") {
        setSidebarMounted(restored.sidebar_expanded);
        setSidebarExpanded(restored.sidebar_expanded);
        try {
          localStorage.setItem(
            "neuroveil_sidebar_expanded",
            restored.sidebar_expanded ? "1" : "0"
          );
        } catch {}
        invoke("set_sidebar_expanded", { expanded: restored.sidebar_expanded }).catch(() => {});
      }
      if (restored.saved_vps) {
        vpsCredsHydratedRef.current = true;
        setVpsCreds((prev) => ({
          ...prev,
          ...restored.saved_vps!,
          password: prev.password,
          ssh_key_passphrase: prev.ssh_key_passphrase || "",
        }));
      }

      if (res.ui_prefs) {
        if (res.ui_prefs.theme) {
          const resolvedTh = resolveThemeId(res.ui_prefs.theme);
          setCurrentThemeId(resolvedTh);
          try {
            localStorage.setItem("neuroveil_theme", resolvedTh);
          } catch {}
        }
        if (res.ui_prefs.language === "ru" || res.ui_prefs.language === "en") {
          setLanguage(res.ui_prefs.language);
          try {
            localStorage.setItem("neuroveil_lang", res.ui_prefs.language);
          } catch {}
        }
        try {
          await invoke("emit_window_event", { event: "ui-prefs-updated", payload: {} });
        } catch {}
      }

      const st = await invoke<VpnStatus>("get_vpn_status");
      applyStatusUpdate(st);
      if (restored.premium) {
        setPremiumState(restored.premium);
      }
      setConfirmFactoryReset(false);
      showNotice(
        "success",
        `Резервная копия восстановлена (туннелей: ${restored.profiles?.length || 0})`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setBackupBusy("idle");
    }
  };

  const handleFactoryReset = async () => {
    setResetBusy(true);
    try {
      const defState = await invoke<AppPersistentState>("factory_reset_app");
      setProfiles([]);
      setSyncedServerProfiles([]);
      setVpsContainers([]);
      setVpsMultiGroups([]);
      if (defState.premium) {
        setPremiumState(defState.premium);
      }
      setIsVpsAdmin(false);
      setSelectedProfileId("");
      setRoutingProfileId("");
      setRouting(defState.routing);
      setRoutingPresets(defState.routing_presets || []);
      setActivePresetId(null);
      setDirectDomainsText((defState.routing?.direct_domains || []).join("\n"));
      setProxyDomainsText((defState.routing?.proxy_domains || []).join("\n"));
      setDirectIpsText((defState.routing?.direct_ips || []).join("\n"));
      setProxyIpsText((defState.routing?.proxy_ips || []).join("\n"));
      setDirectProcessesList(defState.routing?.direct_processes || []);
      setProxyProcessesList(defState.routing?.proxy_processes || []);
      setAutostart(false);
      setStartMinimized(false);
      setCloseToTray(true);
      setAutoConnect(false);
      setKillExternalVpnOnConnect(true);
      setAutoCheckUpdates(true);
      setAutoInstallUpdates(false);
      setWindowScale(1.0);
      invoke("set_window_scale", { scale: 1.0 }).catch(() => {});
      setSidebarExpanded(false);
      setSidebarMounted(false);
      if (!isMobilePlatformRef.current) {
        invoke("set_sidebar_expanded", { expanded: false }).catch(() => {});
      }
      vpsCredsHydratedRef.current = false;
      setVpsCreds((prev) => ({
        ...prev,
        host: "",
        password: "",
        ssh_private_key: "",
        ssh_key_passphrase: "",
        ssh_proxy: "",
        cdn_domain: "",
      }));
      setGeneratedSshKey(null);
      setSshKeyGenPassphrase("");

      setCurrentThemeId(THEMES[0].id);
      setLanguage("ru");
      try {
        localStorage.removeItem("neuroveil_theme");
        localStorage.removeItem("aegis_theme");
        localStorage.removeItem("neuroveil_theme_auto");
        localStorage.removeItem("neuroveil_window_opacity");
        localStorage.removeItem("aegis_window_opacity");
        localStorage.removeItem("neuroveil_lang");
        localStorage.removeItem("aegis_lang");
        localStorage.removeItem("neuroveil_sidebar_expanded");
        localStorage.removeItem("neuroveil_welcome_seen_v1");
        localStorage.removeItem("nv_pending_payment_order_v1");
        localStorage.removeItem("neuroveil_qr_profile");
        await invoke("emit_window_event", { event: "ui-prefs-updated", payload: {} });
      } catch {}

      const st = await invoke<VpnStatus>("get_vpn_status");
      applyStatusUpdate(st);
      setConfirmFactoryReset(false);
      setActiveTab("dashboard");
      showNotice("success", "Все настройки и данные сброшены до заводских");
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setResetBusy(false);
    }
  };

  // Config Editor Popup State
  const [editingProfile, setEditingProfile] = useState<VpnProfile | null>(null);
  const [editForm, setEditForm] = useState<Partial<VpnProfile>>({});
  const [editModeRaw, setEditModeRaw] = useState<boolean>(false);
  const [editRawJson, setEditRawJson] = useState<string>("");
  const [editRawConf, setEditRawConf] = useState<string>("");
  const [rawTextFormat, setRawTextFormat] = useState<"conf" | "json">("conf");
  const [editSaving, setEditSaving] = useState<boolean>(false);

  const loadEditProfile = async (prof: VpnProfile, initialMode: "visual" | "text" = "visual") => {
    setEditingProfile(prof);
    setEditForm({ ...prof });
    setEditRawJson(JSON.stringify(prof, null, 2));
    const isAwgOrWg =
      prof.protocol === "amneziawg" ||
      prof.protocol === "awg_quic" ||
      prof.protocol === "awg_vless" ||
      prof.protocol === "awg2" ||
      prof.protocol === "wireguard";
    if (isAwgOrWg) {
      try {
        const conf = await invoke<string>("export_awg_conf", {
          profileId: prof.id,
          profile: prof,
        });
        setEditRawConf(conf);
        setRawTextFormat("conf");
      } catch {
        setEditRawConf("");
        setRawTextFormat("json");
      }
    } else {
      setEditRawConf("");
      setRawTextFormat("json");
    }
    setEditModeRaw(initialMode === "text");
  };

  const handleOpenEditModal = async (prof: VpnProfile, initialMode: "visual" | "text" = "visual") => {
    try {
      await openPopupWindow("edit", prof.id, initialMode);
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const pendingTrafficDeltaRef = useRef<{ pid: string | null; up: number; down: number }>({
    pid: null,
    up: 0,
    down: 0,
  });

  const flushPendingTrafficDelta = () => {
    const cur = pendingTrafficDeltaRef.current;
    if (!cur.pid || (cur.up <= 0 && cur.down <= 0)) {
      pendingTrafficDeltaRef.current = { pid: null, up: 0, down: 0 };
      return;
    }
    const { pid, up, down } = cur;
    pendingTrafficDeltaRef.current = { pid: null, up: 0, down: 0 };
    setProfiles((prev) =>
      prev.some((p) => p.id === pid)
        ? prev.map((p) =>
            p.id === pid
              ? {
                  ...p,
                  total_up_bytes: (p.total_up_bytes || 0) + up,
                  total_down_bytes: (p.total_down_bytes || 0) + down,
                }
              : p
          )
        : prev
    );
    setSyncedServerProfiles((prev) =>
      prev.some((p) => p.id === pid)
        ? prev.map((p) =>
            p.id === pid
              ? {
                  ...p,
                  total_up_bytes: (p.total_up_bytes || 0) + up,
                  total_down_bytes: (p.total_down_bytes || 0) + down,
                }
              : p
          )
        : prev
    );
  };

  useEffect(() => {
    if (activeTab === "profiles") {
      flushPendingTrafficDelta();
    }
  }, [activeTab]);

  useEffect(() => {
    if (popupMode === "logs") {
      setStatus((prev) => ({
        ...prev,
        logs: latestCoreLogsRef.current,
        log_seq: latestCoreLogSeqRef.current,
      }));
    }
  }, [popupMode]);

  const applyStatusUpdate = (st: VpnStatus) => {
    const curDelta = pendingTrafficDeltaRef.current;
    const activePid = st.connected ? st.active_profile_id || null : null;
    publishTrafficSnapshot({
      downSpeed: st.connected ? st.down_speed || 0 : 0,
      upSpeed: st.connected ? st.up_speed || 0 : 0,
      activeProfileId: activePid,
      activeDeltaBytes:
        activePid && curDelta.pid === activePid ? curDelta.up + curDelta.down : 0,
    });
    const curLogs = st.logs || [];
    const curLogSeq = typeof st.log_seq === "number" ? st.log_seq : curLogs.length;
    latestCoreLogsRef.current = curLogs;
    latestCoreLogSeqRef.current = curLogSeq;

    setStatus((prev) => {
      const logsVisible = popupParamsRef.current.mode === "logs";
      const prevLogs = prev.logs || [];
      const prevSeq = typeof prev.log_seq === "number" ? prev.log_seq : prevLogs.length;
      const sameLogs =
        !logsVisible ||
        (prevSeq === curLogSeq &&
          prevLogs.length === curLogs.length &&
          (prevLogs.length === 0 || prevLogs[prevLogs.length - 1] === curLogs[curLogs.length - 1]));
      if (
        sameLogs &&
        prev.connected === st.connected &&
        prev.active_profile_id === st.active_profile_id &&
        prev.active_profile_name === st.active_profile_name &&
        prev.active_protocol === st.active_protocol &&
        prev.mode === st.mode &&
        prev.split_tunneling === st.split_tunneling &&
        prev.singbox_installed === st.singbox_installed &&
        prev.singbox_version === st.singbox_version &&
        prev.active_port === st.active_port &&
        prev.active_listen_port === st.active_listen_port &&
        prev.is_handshaking === st.is_handshaking &&
        prev.handshake_status === st.handshake_status &&
        prev.is_connecting === st.is_connecting &&
        prev.enigma_rotor_info === st.enigma_rotor_info &&
        prev.veil_transport_info === st.veil_transport_info
      ) {
        return prev;
      }
      return logsVisible ? st : { ...st, logs: prev.logs };
    });
    const wasConnectingBg = prevConnectingStatusRef.current;
    const isConnectingBg = !st.connected && Boolean(st.is_connecting);
    prevConnectingStatusRef.current = isConnectingBg;

    const prevLogSeq = lastStatusLogsLenRef.current;
    lastStatusLogsLenRef.current = curLogSeq;

    if (wasConnectingBg && !st.connected && !isConnectingBg && curLogSeq > prevLogSeq && curLogs.length > 0) {
      const freshCount = Math.min(curLogSeq - prevLogSeq, curLogs.length);
      const fresh = curLogs.slice(curLogs.length - freshCount);
      const errLine = [...fresh]
        .reverse()
        .find((l) => l.includes("[Android VPN]") || l.includes("Ошибка запуска ядра"));
      if (errLine) {
        showNotice("error", errLine.replace(/^\[[^\]]+\]\s*/, ""));
      }
    }

    if ((st.connected || st.is_connecting) && st.active_profile_id) {
      const lp = st.active_listen_port ?? null;
      const ap = st.active_port ?? null;
      const pid = st.active_profile_id;
      if (lp || ap) {
        const updateList = (prev: VpnProfile[]) =>
          prev.some(
            (p) =>
              p.id === pid &&
              ((lp != null && p.listen_port !== lp) || (ap != null && p.port !== ap))
          )
            ? prev.map((p) =>
                p.id === pid
                  ? {
                      ...p,
                      ...(lp != null ? { listen_port: lp } : {}),
                      ...(ap != null ? { port: ap } : {}),
                    }
                  : p
              )
            : prev;
        setProfiles(updateList);
        setSyncedServerProfiles(updateList);
      }
    }
  };

  const handleSaveEditedProfile = async () => {
    if (!editingProfile) return;
    setEditSaving(true);
    try {
      let updatedProfile: VpnProfile;
      if (editModeRaw) {
        try {
          const isConfText = rawTextFormat === "conf";
          if (isConfText) {
            const parsed = await invoke<VpnProfile>("parse_profile_text", { text: editRawConf });
            const keepAwg2 =
              editingProfile.protocol === "awg2" &&
              parsed.awg_jc == null &&
              !parsed.awg_header_protection_key;
            const preservedProto =
              editingProfile.protocol === "awg_quic" || editingProfile.protocol === "awg_vless"
                ? editingProfile.protocol
                : keepAwg2
                ? "awg2"
                : parsed.protocol;
            updatedProfile = {
              ...editingProfile,
              ...parsed,
              id: editingProfile.id,
              name: editForm.name || parsed.name || editingProfile.name,
              protocol: preservedProto,
              awg_version: keepAwg2 ? "2.0" : parsed.awg_version,
              pinned_on_pc: editingProfile.pinned_on_pc,
              auto_rotate_listen_port: editForm.auto_rotate_listen_port ?? editingProfile.auto_rotate_listen_port,
              listen_port: parsed.listen_port ?? editingProfile.listen_port ?? null,
            };
          } else {
            const parsedObj = JSON.parse(editRawJson);
            if (!parsedObj || typeof parsedObj !== "object" || Array.isArray(parsedObj)) {
              throw new Error("Ожидается JSON-объект профиля");
            }
            updatedProfile = {
              ...editingProfile,
              ...parsedObj,
              id: editingProfile.id,
            } as VpnProfile;
          }
        } catch (e: any) {
          showNotice("error", "Ошибка синтаксиса текста конфига: " + e.message);
          setEditSaving(false);
          return;
        }
      } else {
        updatedProfile = {
          ...editingProfile,
          ...editForm,
          port: Number(editForm.port) || editingProfile.port,
          listen_port: editForm.listen_port ? Number(editForm.listen_port) || null : null,
        } as VpnProfile;
      }

      if (updatedProfile.protocol === "awg2") {
        const priv = (updatedProfile.awg_private_key || updatedProfile.password || "").trim();
        updatedProfile.awg_private_key = priv;
        updatedProfile.password = priv;
        updatedProfile.awg_version = "2.0";
        updatedProfile.awg_jc = undefined;
        updatedProfile.awg_jmin = undefined;
        updatedProfile.awg_jmax = undefined;
        updatedProfile.awg_s1 = undefined;
        updatedProfile.awg_s2 = undefined;
        updatedProfile.awg_s3 = undefined;
        updatedProfile.awg_s4 = undefined;
        updatedProfile.awg_h1 = undefined;
        updatedProfile.awg_h2 = undefined;
        updatedProfile.awg_h3 = undefined;
        updatedProfile.awg_h4 = undefined;
        updatedProfile.awg_header_protection_key = undefined;
        updatedProfile.awg_hop_ports = undefined;
        updatedProfile.hop_ports = undefined;
        updatedProfile.awg_persistent_keepalive = undefined;
        updatedProfile.awg_port_probing = false;
      } else if (
        updatedProfile.protocol === "amneziawg" ||
        updatedProfile.protocol === "awg_quic" ||
        updatedProfile.protocol === "awg_vless"
      ) {
        const priv = (updatedProfile.awg_private_key || updatedProfile.password || "").trim();
        updatedProfile.awg_private_key = priv;
        updatedProfile.password = priv;
      }

      const updatedList = await invoke<VpnProfile[]>("add_or_update_profile", {
        profile: updatedProfile,
      });
      setProfiles(updatedList);
      showNotice("success", `Конфигурация «${updatedProfile.name}» успешно сохранена!`);

      // If active profile was updated while connected, restart with updated parameters without rotating ListenPort.
      // Always fetch live status since desktop `popup_edit` does not run a 1s status poll.
      const liveStatus = await invoke<VpnStatus>("get_vpn_status").catch(() => status);
      if (liveStatus.connected && liveStatus.active_profile_id === updatedProfile.id) {
        showNotice("info", "Переподключение туннеля с новыми параметрами...");
        const st = await invoke<VpnStatus>("connect_vpn", {
          profileId: updatedProfile.id,
          mode: liveStatus.mode || routing.mode,
          splitTunneling: liveStatus.split_tunneling ?? routing.split_tunneling,
          preserveListenPort: true,
        });
        applyStatusUpdate(st);
      }
      if (popupParamsRef.current.mode === "edit") {
        await closePopupWindow();
      }
    } catch (err: any) {
      showNotice("error", "Ошибка сохранения профиля: " + String(err));
    } finally {
      setEditSaving(false);
    }
  };

  const applySecurityRoutingToggle = async (
    patch: Partial<RoutingConfig>,
    successMsg: string
  ) => {
    if (toggleBusyRef.current) return;
    toggleBusyRef.current = true;
    const prevRouting = routing;
    const nextRouting: RoutingConfig = {
      ...routing,
      ...patch,
    };
    setRouting(nextRouting);
    try {
      await invoke("save_routing_config", {
        routing: nextRouting,
        profileId: selectedProfileId || null,
      });
      showNotice("success", successMsg);
      const reconnectPid = status.active_profile_id || selectedProfile?.id;
      if (status.connected && reconnectPid) {
        const myGen = ++connectAttemptGenRef.current;
        const isPremPid = (premiumState.safe_profiles || []).some((p) => p.id === reconnectPid);
        const st = isPremPid
          ? await invoke<VpnStatus>("premium_connect", {
              profileId: reconnectPid,
              mode: nextRouting.mode,
              splitTunneling: nextRouting.split_tunneling,
            })
          : await invoke<VpnStatus>("connect_vpn", {
              profileId: reconnectPid,
              mode: nextRouting.mode,
              splitTunneling: nextRouting.split_tunneling,
              preserveListenPort: true,
            });
        if (connectAttemptGenRef.current === myGen) {
          applyStatusUpdate(st);
        }
      }
    } catch (err: any) {
      setRouting(prevRouting);
      showNotice("error", String(err));
    } finally {
      toggleBusyRef.current = false;
    }
  };

  const handleToggleKillSwitch = async () => {
    const nextVal = !routing.kill_switch;
    await applySecurityRoutingToggle(
      { kill_switch: nextVal },
      nextVal
        ? "Kill Switch включен! Трафик будет заблокирован при обрыве VPN"
        : "Kill Switch выключен"
    );
  };

  const handleToggleBlockIpv6 = async () => {
    const nextVal = !(routing.block_ipv6 ?? true);
    await applySecurityRoutingToggle(
      { block_ipv6: nextVal },
      nextVal
        ? "Блокировка IPv6 включена! Утечки через IPv6 устранены"
        : "Блокировка IPv6 отключена"
    );
  };

  const handleToggleTlsFragment = async () => {
    const nextVal = !(routing.tls_fragment ?? true);
    await applySecurityRoutingToggle(
      { tls_fragment: nextVal },
      nextVal ? "TLS фрагментация включена" : "TLS фрагментация отключена"
    );
  };

  const handleUpdateTunSetting = async (
    patch: Partial<Pick<RoutingConfig, "tun_stack" | "tun_mtu" | "udp_timeout_secs">>,
    noticeMsg: string
  ) => {
    if (toggleBusyRef.current) return;
    toggleBusyRef.current = true;
    const prevRouting = routing;
    const nextRouting: RoutingConfig = {
      ...routing,
      ...patch,
    };
    setRouting(nextRouting);
    setProfiles((prev) =>
      prev.map((p) =>
        p.routing ? { ...p, routing: { ...p.routing, ...patch } } : p
      )
    );
    try {
      await invoke("save_routing_config", {
        routing: nextRouting,
        profileId: selectedProfileId || null,
      });
      const reconnectPid = status.active_profile_id || selectedProfile?.id;
      if (status.connected && !connecting && reconnectPid && nextRouting.mode === "tun") {
        const myGen = ++connectAttemptGenRef.current;
        setConnecting(true);
        try {
          const isPremPid = (premiumState.safe_profiles || []).some((p) => p.id === reconnectPid);
          const st = isPremPid
            ? await invoke<VpnStatus>("premium_connect", {
                profileId: reconnectPid,
                mode: nextRouting.mode,
                splitTunneling: nextRouting.split_tunneling,
              })
            : await invoke<VpnStatus>("connect_vpn", {
                profileId: reconnectPid,
                mode: nextRouting.mode,
                splitTunneling: nextRouting.split_tunneling,
                preserveListenPort: true,
              });
          if (connectAttemptGenRef.current === myGen) {
            applyStatusUpdate(st);
            showNotice("success", `${noticeMsg} (адаптер переподключён)`);
          }
        } finally {
          if (connectAttemptGenRef.current === myGen) {
            setConnecting(false);
          }
        }
      } else {
        showNotice("success", noticeMsg);
      }
    } catch (err: any) {
      setRouting(prevRouting);
      showNotice("error", String(err));
    } finally {
      toggleBusyRef.current = false;
    }
  };

  const vpsLogEndRef = useRef<HTMLDivElement>(null);
  const coreLogEndRef = useRef<HTMLDivElement>(null);
  const [toastClosing, setToastClosing] = useState(false);
  const [toastSeq, setToastSeq] = useState(0);
  const toastHideTimerRef = useRef<number | null>(null);
  const toastRemoveTimerRef = useRef<number | null>(null);

  const dismissToast = () => {
    if (toastHideTimerRef.current !== null) {
      window.clearTimeout(toastHideTimerRef.current);
      toastHideTimerRef.current = null;
    }
    if (toastRemoveTimerRef.current !== null) {
      window.clearTimeout(toastRemoveTimerRef.current);
      toastRemoveTimerRef.current = null;
    }
    setToastClosing(true);
    toastRemoveTimerRef.current = window.setTimeout(() => {
      setToast(null);
      setToastClosing(false);
      toastRemoveTimerRef.current = null;
    }, 240);
  };

  const showNotice = (type: "success" | "error" | "info", text: string) => {
    if (toastHideTimerRef.current !== null) {
      window.clearTimeout(toastHideTimerRef.current);
      toastHideTimerRef.current = null;
    }
    if (toastRemoveTimerRef.current !== null) {
      window.clearTimeout(toastRemoveTimerRef.current);
      toastRemoveTimerRef.current = null;
    }
    setToastClosing(false);
    setToastSeq((s) => s + 1);
    setToast({ type, text });
    toastHideTimerRef.current = window.setTimeout(() => {
      toastHideTimerRef.current = null;
      setToastClosing(true);
      toastRemoveTimerRef.current = window.setTimeout(() => {
        setToast(null);
        setToastClosing(false);
        toastRemoveTimerRef.current = null;
      }, 240);
    }, 4500);
  };

  // Initial load & polling
  const initGenRef = useRef(0);
  useEffect(() => {
    let cancelled = false;
    mountedRef.current = true;
    async function init(hydrateVpsCreds = true) {
      const myGen = ++initGenRef.current;
      try {
        invoke<{ platform?: string; is_mobile?: boolean }>("get_platform_info")
          .then((info) => {
            if (cancelled) return;
            if (info?.is_mobile || info?.platform === "android") {
              isMobilePlatformRef.current = true;
              setIsMobilePlatform(true);
              invoke<boolean>("is_battery_optimization_ignored")
                .then((ignored) => {
                  if (!cancelled) setBatteryOptIgnored(Boolean(ignored));
                })
                .catch(() => {});
            }
          })
          .catch(() => {});
        let appState: AppPersistentState | null = null;
        let lastInitErr: unknown = null;
        for (let attempt = 0; attempt < 5; attempt++) {
          if (cancelled || myGen !== initGenRef.current) return;
          try {
            appState = await invoke<AppPersistentState>("get_app_state");
            break;
          } catch (e) {
            lastInitErr = e;
            await new Promise((r) => setTimeout(r, 400));
          }
        }
        if (cancelled || myGen !== initGenRef.current) return;
        if (!appState) {
          throw lastInitErr || new Error("Не удалось загрузить состояние приложения");
        }
        setProfiles(appState.profiles);
        if (appState.premium) {
          setPremiumState(appState.premium);
        }
        const curParams = popupParamsRef.current;
        const initialPid =
          (curParams.mode === "routing_rules" && curParams.profileId) ||
          appState.selected_profile_id ||
          (appState.profiles.length > 0
            ? appState.profiles[0].id
            : appState.premium?.status === "active" &&
              (appState.premium.safe_profiles || []).length > 0
            ? appState.premium.safe_profiles[0].id
            : "");
        setSelectedProfileId(initialPid);
        setRoutingProfileId(initialPid);
        const initialRouting: RoutingConfig = appState.routing;
        const hasRoutingEditorOpen =
          curParams.mode === "routing_rules" ||
          (isMobilePlatformRef.current &&
            mobilePopupStackRef.current.some((e) => e.mode === "routing_rules"));
        const shouldSkipRoutingOverwrite =
          hasRoutingEditorOpen ||
          (curParams.mode === "processes" &&
            (isMobilePlatformRef.current || routingLoadedForPidRef.current === initialPid));
        if (!shouldSkipRoutingOverwrite) {
          if (curParams.mode === "processes") {
            routingLoadedForPidRef.current = initialPid || "__default__";
          }
          setRouting(initialRouting);
          setDirectDomainsText((initialRouting.direct_domains || []).join("\n"));
          setProxyDomainsText((initialRouting.proxy_domains || []).join("\n"));
          setDirectIpsText((initialRouting.direct_ips || []).join("\n"));
          setProxyIpsText((initialRouting.proxy_ips || []).join("\n"));
          setDirectProcessesList(initialRouting.direct_processes || []);
          setProxyProcessesList(initialRouting.proxy_processes || []);
        } else if (hasRoutingEditorOpen) {
          setRouting(initialRouting);
        }

        if (Array.isArray(appState.routing_presets)) {
          setRoutingPresets(appState.routing_presets);
        }
        if (appState.active_preset_id !== undefined) {
          setActivePresetId(appState.active_preset_id || null);
        }
        if (appState.saved_vps && (hydrateVpsCreds || !vpsCredsHydratedRef.current)) {
          vpsCredsHydratedRef.current = true;
          const savedH1 = appState.saved_vps!.awg_h1;
          const savedH2 = appState.saved_vps!.awg_h2;
          const savedH3 = appState.saved_vps!.awg_h3;
          const savedH4 = appState.saved_vps!.awg_h4;
          setVpsCreds((prev) => ({
            ...prev,
            ...appState.saved_vps!,
            deploy_vless: appState.saved_vps!.deploy_vless !== undefined ? appState.saved_vps!.deploy_vless : true,
            deploy_hy2: appState.saved_vps!.deploy_hy2 !== undefined ? appState.saved_vps!.deploy_hy2 : true,
            deploy_tuic: false,
            deploy_ss: false,
            deploy_awg: appState.saved_vps!.deploy_awg !== undefined ? appState.saved_vps!.deploy_awg : true,
            deploy_awg_quic: false,
            deploy_awg_vless: appState.saved_vps!.deploy_awg_vless !== undefined ? appState.saved_vps!.deploy_awg_vless : true,
            deploy_awg2: false,
            deploy_wg: appState.saved_vps!.deploy_wg !== undefined ? appState.saved_vps!.deploy_wg : false,
            deploy_ssh: false,
            deploy_shadowtls: false,
            shadowtls_port: appState.saved_vps!.shadowtls_port || 8443,
            shadowtls_sni: appState.saved_vps!.shadowtls_sni || "www.microsoft.com",
            deploy_vless_ws: false,
            vless_ws_port: appState.saved_vps!.vless_ws_port || 2096,
            cdn_domain: appState.saved_vps!.cdn_domain || "",
            deploy_webrtc: false,
            webrtc_port: appState.saved_vps!.webrtc_port || 3478,
            awg_port: (appState.saved_vps!.awg_port && appState.saved_vps!.awg_port !== 51820) ? appState.saved_vps!.awg_port : getRandomInt(21000, 55000),
            awg_hop_ports: appState.saved_vps!.awg_hop_ports || "20000:65000",
            awg_jc: appState.saved_vps!.awg_jc ?? 5,
            awg_jmin: appState.saved_vps!.awg_jmin ?? 10,
            awg_jmax: appState.saved_vps!.awg_jmax ?? 50,
            awg_s1: appState.saved_vps!.awg_s1 ?? 12,
            awg_s2: appState.saved_vps!.awg_s2 ?? 12,
            awg_s3: appState.saved_vps!.awg_s3 ?? 12,
            awg_s4: appState.saved_vps!.awg_s4 ?? 12,
            awg_h1: savedH1 && savedH1 !== "1" ? savedH1 : String(getRandomInt(100000000, 499999999)),
            awg_h2: savedH2 && savedH2 !== "2" ? savedH2 : String(getRandomInt(500000000, 999999999)),
            awg_h3: savedH3 && savedH3 !== "3" ? savedH3 : String(getRandomInt(1000000000, 1499999999)),
            awg_h4: savedH4 && savedH4 !== "4" ? savedH4 : String(getRandomInt(1500000000, 2140000000)),
            awg2_port: (appState.saved_vps!.awg2_port && appState.saved_vps!.awg2_port !== 51821) ? appState.saved_vps!.awg2_port : getRandomInt(21000, 55000),
            wg_port: appState.saved_vps!.wg_port || 51820,
            vless_port: appState.saved_vps!.vless_port || 443,
            hy2_port: appState.saved_vps!.hy2_port || 8443,
            tuic_port: appState.saved_vps!.tuic_port || 9443,
            ss_port: appState.saved_vps!.ss_port || 8388,
            ss_method: appState.saved_vps!.ss_method || "2022-blake3-aes-128-gcm",
            reality_sni: appState.saved_vps!.reality_sni || "www.microsoft.com",
            deploy_veil:
              appState.saved_vps!.deploy_veil !== undefined
                ? Boolean(appState.saved_vps!.deploy_veil)
                : true,
            veil_port: appState.saved_vps!.veil_port || 2083,
            veil_sni: appState.saved_vps!.veil_sni || "www.microsoft.com",
            veil_domain: appState.saved_vps!.veil_domain ?? "",
            veil_facade_url: appState.saved_vps!.veil_facade_url ?? "",
            veil_quic_obfs:
              appState.saved_vps!.veil_quic_obfs !== undefined
                ? Boolean(appState.saved_vps!.veil_quic_obfs)
                : true,
            deploy_obscure:
              appState.saved_vps!.deploy_obscure !== undefined
                ? Boolean(appState.saved_vps!.deploy_obscure)
                : true,
            obscure_port: appState.saved_vps!.obscure_port || 2087,
            obscure_sni: appState.saved_vps!.obscure_sni || "www.microsoft.com",
            obscure_mode: appState.saved_vps!.obscure_mode || "h2",
            obscure_relay_url: appState.saved_vps!.obscure_relay_url ?? "",
            enable_ufw:
              appState.saved_vps!.enable_ufw !== undefined
                ? Boolean(appState.saved_vps!.enable_ufw)
                : true,
            block_ru_on_vps: Boolean(appState.saved_vps!.block_ru_on_vps),
            ssh_auth_mode:
              appState.saved_vps!.ssh_auth_mode === "key" ? "key" : "password",
            ssh_private_key: prev.ssh_private_key || "",
            has_saved_ssh_key: Boolean(appState.saved_vps!.has_saved_ssh_key),
            ssh_key_passphrase: prev.ssh_key_passphrase || "",
            setup_ssh_key_on_deploy: Boolean(appState.saved_vps!.setup_ssh_key_on_deploy),
            disable_ssh_password_auth: Boolean(appState.saved_vps!.disable_ssh_password_auth),
            password: prev.password,
          }));
        }

        if (appState.autostart !== undefined) setAutostart(appState.autostart);
        if (appState.start_minimized !== undefined) setStartMinimized(appState.start_minimized);
        if (appState.close_to_tray !== undefined) setCloseToTray(appState.close_to_tray);
        if (appState.auto_connect !== undefined) setAutoConnect(appState.auto_connect);
        if (appState.kill_external_vpn_on_connect !== undefined) {
          setKillExternalVpnOnConnect(appState.kill_external_vpn_on_connect);
        }
        if (appState.auto_check_updates !== undefined) {
          setAutoCheckUpdates(appState.auto_check_updates);
        }
        if (appState.auto_install_updates !== undefined) {
          setAutoInstallUpdates(appState.auto_install_updates);
        }
        if (typeof appState.window_scale === "number" && Number.isFinite(appState.window_scale)) {
          setWindowScale(Math.max(0.65, Math.min(1.25, appState.window_scale)));
        }
        if (!isMobilePlatformRef.current && typeof appState.sidebar_expanded === "boolean") {
          setSidebarMounted(appState.sidebar_expanded);
          setSidebarExpanded(appState.sidebar_expanded);
          try {
            localStorage.setItem(
              "neuroveil_sidebar_expanded",
              appState.sidebar_expanded ? "1" : "0"
            );
          } catch {}
        }
        if (appState.language) {
          setLanguage(appState.language as Language);
          try {
            localStorage.setItem("neuroveil_lang", appState.language);
          } catch {}
        }

        const st = await invoke<VpnStatus>("get_vpn_status");
        if (!cancelled) {
          // Preserve in-memory session traffic delta for Premium profiles (which don't persist
          // total_up_bytes/total_down_bytes in state.json) across background "state-updated" refreshes
          const activeIsPrem = Boolean(
            st.connected &&
              st.active_profile_id &&
              (appState.premium?.safe_profiles || []).some((sp) => sp.id === st.active_profile_id)
          );
          if (!activeIsPrem || pendingTrafficDeltaRef.current.pid !== st.active_profile_id) {
            pendingTrafficDeltaRef.current = { pid: null, up: 0, down: 0 };
          }
          applyStatusUpdate(st);
        }
      } catch (err) {
        if (!cancelled) {
          console.error("Failed to load initial state:", err);
        }
      }
    }
    void init(true);

    let isPolling = false;
    let lastTrackedPid: string | null = null;
    let lastUp = 0;
    let lastDown = 0;
    const pollStatusOnce = async () => {
      if (cancelled || isPolling || document.hidden) return;
      isPolling = true;
      try {
        const st = await invoke<VpnStatus>("get_vpn_status");
        if (cancelled) return;
        if (st.connected && st.active_profile_id) {
          if (lastTrackedPid !== st.active_profile_id) {
            flushPendingTrafficDelta();
            lastTrackedPid = st.active_profile_id;
            lastUp = st.up_bytes;
            lastDown = st.down_bytes;
            pendingTrafficDeltaRef.current = { pid: st.active_profile_id, up: 0, down: 0 };
          } else {
            const deltaUp = st.up_bytes >= lastUp ? st.up_bytes - lastUp : st.up_bytes;
            const deltaDown = st.down_bytes >= lastDown ? st.down_bytes - lastDown : st.down_bytes;
            lastUp = st.up_bytes;
            lastDown = st.down_bytes;
            if (deltaUp > 0 || deltaDown > 0) {
              const cur = pendingTrafficDeltaRef.current;
              if (cur.pid === st.active_profile_id) {
                cur.up += deltaUp;
                cur.down += deltaDown;
              } else {
                pendingTrafficDeltaRef.current = {
                  pid: st.active_profile_id,
                  up: deltaUp,
                  down: deltaDown,
                };
              }
            }
          }
        } else {
          if (lastTrackedPid !== null) {
            flushPendingTrafficDelta();
          }
          lastTrackedPid = null;
          lastUp = 0;
          lastDown = 0;
        }
        applyStatusUpdate(st);
      } catch (_) {
      } finally {
        isPolling = false;
      }
    };
    const deskPopup = initialDesktopPopupModeRef.current;
    const needsLiveStatusPolling =
      !deskPopup ||
      deskPopup === "logs" ||
      deskPopup === "speedtest" ||
      deskPopup === "vps" ||
      deskPopup === "vps_admin";
    let statusInterval: ReturnType<typeof setInterval> | null = null;
    const startStatusPolling = () => {
      if (!needsLiveStatusPolling || statusInterval !== null || cancelled) return;
      statusInterval = setInterval(() => {
        void pollStatusOnce();
      }, 1000);
    };
    const stopStatusPolling = () => {
      if (statusInterval !== null) {
        clearInterval(statusInterval);
        statusInterval = null;
      }
    };
    if (!document.hidden && needsLiveStatusPolling) {
      startStatusPolling();
    }
    const handleVisibilityPoll = () => {
      if (!needsLiveStatusPolling) return;
      if (document.hidden) {
        stopStatusPolling();
      } else {
        void pollStatusOnce();
        startStatusPolling();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityPoll);

    const syncPrefsFromStorage = () => {
      try {
        const th = localStorage.getItem("neuroveil_theme") || localStorage.getItem("aegis_theme");
        if (th) setCurrentThemeId(resolveThemeId(th));
        const lg = localStorage.getItem("neuroveil_lang") as Language | null;
        if (lg) setLanguage(lg);
      } catch {}
    };
    window.addEventListener("storage", syncPrefsFromStorage);

    const handlePopState = () => {
      if (!isMobilePlatformRef.current) return;
      if (suppressNextPopStateRef.current > 0) {
        suppressNextPopStateRef.current -= 1;
        return;
      }
      if (deferredMobileRoutingReloadRef.current) {
        deferredMobileRoutingReloadRef.current = false;
        void syncRoutingRef.current(buildCurrentRoutingObjectRef.current(), false);
      }
      if (mobilePopupStackRef.current.length > 0) {
        const closing = mobilePopupStackRef.current[mobilePopupStackRef.current.length - 1];
        if (closing?.mode === "routing_rules") {
          restoreRoutingDraftToLiveRef.current();
        }
        if (closing?.mode === "qr") {
          qrLoadGenRef.current += 1;
          setQrModalProfile(null);
          setQrDataUrl("");
          try {
            localStorage.removeItem("neuroveil_qr_profile");
          } catch {}
        }
        const nextStack = mobilePopupStackRef.current.slice(0, -1);
        mobilePopupStackRef.current = nextStack;
        loadedQrKeyRef.current = null;
        loadedEditKeyRef.current = null;
        const top =
          nextStack.length > 0
            ? nextStack[nextStack.length - 1]
            : { mode: null, profileId: null, submode: null };
        setPopupParams(top);
      }
    };
    window.addEventListener("popstate", handlePopState);

    const unlistenUiPrefsPromise = listen("ui-prefs-updated", () => {
      if (!cancelled) syncPrefsFromStorage();
    });

    const needsVpsLogs = !deskPopup || deskPopup === "vps" || deskPopup === "vps_admin";
    const unlistenPromise = needsVpsLogs
      ? listen<string>("vps-log", (event) => {
          if (!cancelled) {
            setVpsLogs((prev) => {
              const next = [...prev, event.payload];
              return next.length > 600 ? next.slice(next.length - 600) : next;
            });
          }
        })
      : Promise.resolve(() => {});

    const unlistenUpdateProgressPromise = listen<AppUpdateProgressEvent>(
      "app-update-progress",
      (event) => {
        if (!cancelled) setUpdateProgress(event.payload);
      }
    );

    const unlistenStatePromise = listen("state-updated", () => {
      if (cancelled) return;
      if (popupParamsRef.current.mode === "routing_rules" && savingPresetDraftRef.current) {
        return;
      }
      void init(false);
    });

    const unlistenPopupParamsPromise = listen<{
      mode?: string;
      profileId?: string | null;
      submode?: string | null;
    }>("popup-params", (event) => {
      if (cancelled) return;
      if (!isMobilePlatformRef.current) {
        const ownMode = initialDesktopPopupModeRef.current;
        if (!ownMode) return;
        if (event.payload.mode && event.payload.mode !== ownMode) return;
      }
      const nextMode = event.payload.mode || popupParamsRef.current.mode;
      const nextSubmode = event.payload.submode ?? null;
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      if (nextMode === "qr") {
        qrLoadGenRef.current += 1;
        setQrModalProfile(null);
        setQrDataUrl("");
      }
      if (nextMode === "routing_rules" && nextSubmode !== popupParamsRef.current.submode) {
        routingLoadedForPidRef.current = null;
        loadedPresetDraftKeyRef.current = null;
      }
      setPopupParams((prev) => ({
        mode: event.payload.mode || prev.mode,
        profileId: event.payload.profileId ?? null,
        submode: nextSubmode,
        nonce: (prev.nonce || 0) + 1,
      }));
    });

    const unlistenProcessPickedPromise = listen<{
      target?: "proxy" | "direct";
      item?: string;
    }>("process-picked", (event) => {
      if (cancelled) return;
      if (popupParamsRef.current.mode === "routing_rules" && event.payload?.item) {
        const targetMode = event.payload.target === "direct" ? "direct" : "proxy";
        addProcessItemRef.current(targetMode, event.payload.item);
      }
    });

    const unlistenConfirmCleanPromise = listen("confirm-clean-vps", () => {
      if (cancelled) return;
      if (popupParamsRef.current.mode === "vps") {
        void handleCleanVpsRef.current();
      }
    });

    const unlistenPremiumQrPromise = listen<{ plan_name?: string; key_masked?: string }>(
      "premium-qr-activated",
      (event) => {
        if (cancelled) return;
        void init(false);
        if (popupParamsRef.current.mode === "key") {
          void closePopupWindow();
        }
        setActiveTab("premium");
        const planLabel = event.payload?.plan_name ? ` «${event.payload.plan_name}»` : "";
        showNotice("success", `Подписка NeuroVeil Premium${planLabel} активирована по QR-коду!`);
      }
    );

    const refreshBatteryOptStatus = () => {
      if (cancelled || !isMobilePlatformRef.current) return;
      invoke<boolean>("is_battery_optimization_ignored")
        .then((ignored) => {
          if (!cancelled) setBatteryOptIgnored(Boolean(ignored));
        })
        .catch(() => {});
    };
    window.addEventListener("focus", refreshBatteryOptStatus);
    document.addEventListener("visibilitychange", refreshBatteryOptStatus);

    return () => {
      cancelled = true;
      mountedRef.current = false;
      stopStatusPolling();
      if (routingSavedBadgeTimerRef.current) {
        clearTimeout(routingSavedBadgeTimerRef.current);
        routingSavedBadgeTimerRef.current = null;
      }
      if (toastHideTimerRef.current) {
        clearTimeout(toastHideTimerRef.current);
        toastHideTimerRef.current = null;
      }
      if (toastRemoveTimerRef.current) {
        clearTimeout(toastRemoveTimerRef.current);
        toastRemoveTimerRef.current = null;
      }
      if (confirmDeletePresetTimerRef.current) {
        clearTimeout(confirmDeletePresetTimerRef.current);
        confirmDeletePresetTimerRef.current = null;
      }
      window.removeEventListener("focus", refreshBatteryOptStatus);
      document.removeEventListener("visibilitychange", refreshBatteryOptStatus);
      document.removeEventListener("visibilitychange", handleVisibilityPoll);
      window.removeEventListener("storage", syncPrefsFromStorage);
      window.removeEventListener("popstate", handlePopState);
      unlistenUiPrefsPromise.then((u) => u()).catch(() => {});
      unlistenPromise.then((u) => u()).catch(() => {});
      unlistenUpdateProgressPromise.then((u) => u()).catch(() => {});
      unlistenStatePromise.then((u) => u()).catch(() => {});
      unlistenPopupParamsPromise.then((u) => u()).catch(() => {});
      unlistenProcessPickedPromise.then((u) => u()).catch(() => {});
      unlistenConfirmCleanPromise.then((u) => u()).catch(() => {});
      unlistenPremiumQrPromise.then((u) => u()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!status.is_connecting && !status.is_handshaking) return;
    let cancelled = false;
    let busy = false;
    const fastTimer = setInterval(async () => {
      if (cancelled || busy || document.hidden) return;
      busy = true;
      try {
        const st = await invoke<VpnStatus>("get_vpn_status");
        if (!cancelled) applyStatusUpdate(st);
      } catch {
      } finally {
        busy = false;
      }
    }, 400);
    return () => {
      cancelled = true;
      clearInterval(fastTimer);
    };
  }, [status.is_connecting, status.is_handshaking]);

  // Periodically check for running third-party VPN clients on desktop main window
  // Delay initial probe so Windows boot / startup core version check / auto-connect settle first.
  useEffect(() => {
    if (isMobilePlatform || popupParams.mode) return;
    let cancelled = false;
    let busy = false;
    const checkExternal = async () => {
      if (cancelled || busy || document.hidden) return;
      busy = true;
      try {
        const rep = await invoke<ExternalVpnReport>("detect_external_vpn");
        if (!cancelled) setExternalVpn(rep);
      } catch {
      } finally {
        busy = false;
      }
    };
    const initialTimer = setTimeout(() => void checkExternal(), 4500);
    const timer = setInterval(() => void checkExternal(), 20000);
    return () => {
      cancelled = true;
      clearTimeout(initialTimer);
      clearInterval(timer);
    };
  }, [isMobilePlatform, popupParams.mode]);

  // Refresh external VPN conflict banner immediately after connecting (e.g. after auto-kill on connect)
  useEffect(() => {
    if (isMobilePlatform || popupParams.mode || !status.connected) return;
    let cancelled = false;
    const t = setTimeout(() => {
      invoke<ExternalVpnReport>("detect_external_vpn")
        .then((rep) => {
          if (!cancelled) setExternalVpn(rep);
        })
        .catch(() => {});
    }, 600);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [isMobilePlatform, popupParams.mode, status.connected]);

  useEffect(() => {
    if (vpsLogs.length === 0) return;
    const endEl = vpsLogEndRef.current;
    const container = endEl?.parentElement;
    if (container) {
      container.scrollTop = container.scrollHeight;
    }
  }, [vpsLogs]);

  useEffect(() => {
    if (popupParams.mode !== "qr") return;
    const key = `${popupParams.profileId || "__first__"}:${popupParams.nonce || 0}`;
    if (loadedQrKeyRef.current === key) return;
    let cancelled = false;
    (async () => {
      let target: VpnProfile | undefined;
      try {
        const pending = await invoke<VpnProfile | null>("take_pending_qr_profile");
        if (pending && (!popupParams.profileId || pending.id === popupParams.profileId)) {
          target = pending;
        }
      } catch {}
      if (!target && popupParams.profileId) {
        target = profiles.find((p) => p.id === popupParams.profileId);
      }
      if (!target && profiles.length > 0 && !popupParams.profileId) {
        target = profiles[0];
      }
      if (!cancelled && target) {
        loadedQrKeyRef.current = key;
        void loadQrForProfile(target);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [popupParams.mode, popupParams.profileId, popupParams.nonce, profiles]);

  useEffect(() => {
    if (popupParams.mode !== "edit" || profiles.length === 0) return;
    const sub = popupParams.submode === "text" ? "text" : "visual";
    const key = `${popupParams.profileId || "__first__"}:${sub}:${popupParams.nonce || 0}`;
    if (loadedEditKeyRef.current === key) return;
    const target = profiles.find((p) => p.id === popupParams.profileId) || profiles[0];
    if (target) {
      loadedEditKeyRef.current = key;
      void loadEditProfile(target, sub);
    }
  }, [popupParams.mode, popupParams.profileId, popupParams.submode, popupParams.nonce, profiles]);

  useEffect(() => {
    if (popupParams.mode !== "processes") return;
    void loadRunningProcesses();
  }, [popupParams.mode, popupParams.submode]);

  const loadTelemetryReport = async (showSpinner = false) => {
    if (showSpinner) setTelemetryLoading(true);
    try {
      const rep = await invoke<TelemetryReportResponse>("get_telemetry_report");
      setTelemetryReport(rep);
    } catch {
    } finally {
      if (showSpinner) setTelemetryLoading(false);
    }
  };

  const handleTogglePassiveTelemetry = async () => {
    const next = !(telemetryReport?.enabled ?? true);
    try {
      await invoke<boolean>("set_passive_telemetry_enabled", { enabled: next });
      await loadTelemetryReport(false);
    } catch {}
  };

  const handleExportTelemetry = async (format: "csv" | "json") => {
    setTelemetryExportMsg(null);
    try {
      const savedPath = await invoke<string | null>("export_telemetry_file", { format });
      if (savedPath) {
        setTelemetryExportMsg(`Сохранено: ${savedPath}`);
        setTimeout(() => setTelemetryExportMsg(null), 5000);
      }
    } catch (e: any) {
      setTelemetryExportMsg(`Ошибка экспорта: ${String(e)}`);
    }
  };

  const handleClearTelemetry = async () => {
    if (!telemetryClearConfirm) {
      setTelemetryClearConfirm(true);
      setTimeout(() => setTelemetryClearConfirm(false), 4000);
      return;
    }
    setTelemetryClearConfirm(false);
    try {
      const rep = await invoke<TelemetryReportResponse>("clear_telemetry_history");
      setTelemetryReport(rep);
    } catch {}
  };

  const handleCopyTelemetryComparison = async () => {
    if (!telemetryReport) return;
    const lines: string[] = [
      `NeuroVeil VPN v${APP_VERSION} — Сравнение протоколов и аналитика`,
      `Пассивный сбор: ${telemetryReport.enabled ? "ВКЛ" : "ВЫКЛ"} | Сессий: ${telemetryReport.sessions.length} | Speedtest: ${telemetryReport.speedtests.length}`,
      "",
      "=== СВОДКА ПО ПРОТОКОЛАМ ===",
      ...telemetryReport.summaries.map(
        (s) =>
          `${s.protocol.toUpperCase()}: сессий ${s.sessions_count} (${formatTelemetryDuration(
            s.total_duration_secs
          )}) | HS ${
            s.handshake_success_pct != null ? `${s.handshake_success_pct.toFixed(0)}%` : "—"
          } (${s.avg_handshake_ms ?? "—"} мс) | Актив ↓${
            s.avg_active_down_mbps != null ? s.avg_active_down_mbps.toFixed(1) : "—"
          } / ↑${
            s.avg_active_up_mbps != null ? s.avg_active_up_mbps.toFixed(1) : "—"
          } Мбит/с (Пик ↓${
            s.peak_down_mbps != null ? s.peak_down_mbps.toFixed(1) : "—"
          } / ↑${
            s.peak_up_mbps != null ? s.peak_up_mbps.toFixed(1) : "—"
          }) | Пинг ${
            s.avg_ping_ms != null ? Math.round(s.avg_ping_ms) : "—"
          } мс (P95 ${s.p95_ping_ms ?? "—"}, джит ${
            s.avg_jitter_ms != null ? s.avg_jitter_ms.toFixed(1) : "—"
          }, потери ${
            s.packet_loss_pct != null ? `${s.packet_loss_pct.toFixed(1)}%` : "—"
          }, зависаний ${s.stalls_total}) | Speedtest (${s.speedtest_count}): ↓${
            s.speedtest_avg_down_mbps != null ? s.speedtest_avg_down_mbps.toFixed(1) : "—"
          } / ↑${
            s.speedtest_avg_up_mbps != null ? s.speedtest_avg_up_mbps.toFixed(1) : "—"
          } Мбит/с`
      ),
    ];
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      setTelemetryCopied(true);
      setTimeout(() => setTelemetryCopied(false), 2000);
    } catch {}
  };

  const handleRunSpeedTest = async (quickOnly = false, overrideUseVpn?: boolean) => {
    if (speedTestRunningRef.current) return;
    const myGen = ++speedTestGenRef.current;
    speedTestRunningRef.current = true;
    const useVpn = overrideUseVpn !== undefined ? overrideUseVpn : speedTestUseVpn;
    setSpeedTestRunning(true);
    setSpeedTestError(null);
    setSpeedTestCopied(false);
    try {
      const res = await invoke<SpeedTestProgressEvent>("run_connection_speed_test", {
        useVpnTunnel: useVpn,
        quickOnly,
      });
      if (!mountedRef.current || speedTestGenRef.current !== myGen) return;
      setSpeedTestData(res);
      void loadTelemetryReport(false);
    } catch (e: any) {
      if (!mountedRef.current || speedTestGenRef.current !== myGen) return;
      setSpeedTestError(String(e));
    } finally {
      if (speedTestGenRef.current === myGen) {
        speedTestRunningRef.current = false;
        if (mountedRef.current) {
          setSpeedTestRunning(false);
        }
      }
    }
  };

  const handleStopSpeedTest = async () => {
    speedTestGenRef.current += 1;
    speedTestRunningRef.current = false;
    setSpeedTestRunning(false);
    try {
      await invoke("cancel_connection_speed_test");
    } catch {}
  };

  const handleCopySpeedTestReport = async () => {
    if (!speedTestData) return;
    const d = speedTestData;
    const lines = [
      `NeuroVeil VPN v${APP_VERSION} — Отчёт теста соединения`,
      `Маршрут: ${
        d.route_used === "vpn_tunnel"
          ? `VPN-туннель (${status.active_profile_name || status.active_protocol || "SOCKS/TUN"})`
          : d.route_used === "system_tun"
          ? `Системный TUN (${status.active_profile_name || "VPN"})`
          : "Прямое соединение (без VPN)"
      }`,
      d.external_ip ? `Внешний IP: ${d.external_ip}${d.country ? ` (${d.country}${d.city ? `, ${d.city}` : ""})` : ""}` : "",
      d.isp ? `Провайдер / ASN: ${d.isp}` : "",
      d.colo ? `Узел Cloudflare: ${d.colo}` : "",
      `Пинг (мс): Мин ${d.ping_min_ms ?? "—"} | Сред ${d.ping_avg_ms ?? "—"} | Макс ${d.ping_max_ms ?? "—"} | Джиттер ${d.jitter_ms ?? "—"} | Потери ${d.packet_loss_pct ?? "—"}%`,
      d.vps_rtt_ms != null ? `Пинг до VPS: ${d.vps_rtt_ms} мс` : "",
      d.download_avg_mbps != null
        ? `Скачивание (Мбит/с): Сред ${d.download_avg_mbps} | Мин ${d.download_min_mbps ?? "—"} | Макс ${d.download_max_mbps ?? "—"} (${(d.download_bytes / (1024 * 1024)).toFixed(1)} МБ)`
        : "",
      d.upload_avg_mbps != null
        ? `Отдача (Мбит/с): Сред ${d.upload_avg_mbps} | Мин ${d.upload_min_mbps ?? "—"} | Макс ${d.upload_max_mbps ?? "—"} (${(d.upload_bytes / (1024 * 1024)).toFixed(1)} МБ)`
        : "",
      d.ipv6_reachable != null ? `IPv6: ${d.ipv6_reachable ? "Доступен" : "Не обнаружен / защищён"}` : "",
      d.services.length > 0
        ? `Сервисы: ${d.services
            .map((s) => `${s.name}: ${s.reachable ? `${s.latency_ms ?? 0} мс` : "недоступен"}`)
            .join(", ")}`
        : "",
    ].filter(Boolean);
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      setSpeedTestCopied(true);
      setTimeout(() => setSpeedTestCopied(false), 2000);
    } catch {}
  };

  useEffect(() => {
    if (popupParams.mode !== "speedtest") return;
    let active = true;
    const unlistenPromise = listen<SpeedTestProgressEvent>("speedtest-progress", (ev) => {
      if (active) setSpeedTestData(ev.payload);
    });
    void loadTelemetryReport(true);
    // Auto-run lightweight ping + GeoIP + service check on modal open
    void handleRunSpeedTest(true);
    return () => {
      active = false;
      speedTestGenRef.current += 1;
      speedTestRunningRef.current = false;
      setSpeedTestRunning(false);
      void invoke("cancel_connection_speed_test").catch(() => {});
      unlistenPromise.then((u) => u()).catch(() => {});
    };
  }, [popupParams.mode]);

  useEffect(() => {
    if (popupParams.mode !== "speedtest" || speedTestSubTab !== "analytics") return;
    void loadTelemetryReport(false);
    const id = window.setInterval(() => {
      if (!document.hidden) void loadTelemetryReport(false);
    }, 3000);
    return () => window.clearInterval(id);
  }, [popupParams.mode, speedTestSubTab]);

  useEffect(() => {
    if (popupParams.mode !== "routing_rules") return;
    if (!popupParams.profileId || profiles.length === 0) return;
    if (routingLoadedForPidRef.current === popupParams.profileId) return;
    const prof = profiles.find((p) => p.id === popupParams.profileId);
    if (prof) {
      routingLoadedForPidRef.current = prof.id;
      setRoutingProfileId(prof.id);
    }
  }, [popupParams.mode, popupParams.profileId, profiles]);

  restoreRoutingDraftToLiveRef.current = () => {
    setProxyProcessesList(routing.proxy_processes || []);
    setDirectProcessesList(routing.direct_processes || []);
    setProxyDomainsText((routing.proxy_domains || []).join("\n"));
    setDirectDomainsText((routing.direct_domains || []).join("\n"));
    setProxyIpsText((routing.proxy_ips || []).join("\n"));
    setDirectIpsText((routing.direct_ips || []).join("\n"));
  };

  // Initialize preset draft state when opening the routing_rules preset editor modal
  useEffect(() => {
    const hasRoutingRulesInMobileStack =
      isMobilePlatformRef.current &&
      mobilePopupStackRef.current.some((e) => e.mode === "routing_rules");
    if (popupParams.mode !== "routing_rules") {
      // On Android, opening the "processes" picker pushes on top of "routing_rules" in mobilePopupStack.
      // Keep `loadedPresetDraftKeyRef` intact while "routing_rules" stays on the stack so returning
      // from the app picker does NOT re-initialize and wipe the user's selected apps!
      if (!hasRoutingRulesInMobileStack) {
        loadedPresetDraftKeyRef.current = null;
      }
      return;
    }
    const rawSub = popupParams.submode || "proxy";
    const [, rawEditId] = rawSub.split("|");
    const editId = rawEditId?.trim() || null;

    if (editId) {
      const existing = routingPresets.find((p) => p.id === editId);
      if (!existing) return;
      const key = `edit:${editId}`;
      if (loadedPresetDraftKeyRef.current === key) return;
      loadedPresetDraftKeyRef.current = key;
      setPresetDraftName(existing.name || "");
      setPresetNameError(false);
      setProxyProcessesList([...(existing.proxy_processes || [])]);
      setDirectProcessesList([...(existing.direct_processes || [])]);
      setProxyDomainsText((existing.proxy_domains || []).join("\n"));
      setDirectDomainsText((existing.direct_domains || []).join("\n"));
      setProxyIpsText((existing.proxy_ips || []).join("\n"));
      setDirectIpsText((existing.direct_ips || []).join("\n"));
    } else {
      const key = `new:${rawSub}`;
      if (loadedPresetDraftKeyRef.current === key) return;
      loadedPresetDraftKeyRef.current = key;
      setPresetDraftName("");
      setPresetNameError(false);
      setProxyProcessesList([]);
      setDirectProcessesList([]);
      setProxyDomainsText("");
      setDirectDomainsText("");
      setProxyIpsText("");
      setDirectIpsText("");
    }
  }, [popupParams.mode, popupParams.submode, routingPresets]);

  // Live subscription days counter tick + silent background Premium sync (main window only)
  const hasAnyPremiumSub =
    premiumState.status === "active" ||
    Boolean(premiumState.key_masked) ||
    (premiumState.subscriptions || []).length > 0;

  useEffect(() => {
    const tickIfVisible = () => {
      if (!document.hidden) {
        setClockNowSec(Math.floor(Date.now() / 1000));
      }
    };
    const timer = window.setInterval(tickIfVisible, 60_000);
    window.addEventListener("focus", tickIfVisible);
    document.addEventListener("visibilitychange", tickIfVisible);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", tickIfVisible);
      document.removeEventListener("visibilitychange", tickIfVisible);
    };
  }, []);

  useEffect(() => {
    if (!hasAnyPremiumSub) return;
    if (!isMobilePlatformRef.current && initialDesktopPopupModeRef.current) return;
    let cancelled = false;
    const silentSync = async (minGapMs: number) => {
      const nowMs = Date.now();
      if (nowMs - lastAutoPremiumSyncMsRef.current < minGapMs) return;
      lastAutoPremiumSyncMsRef.current = nowMs;
      try {
        const fresh = await invoke<PremiumSubscriptionState>("premium_sync", {
          subscriptionId: null,
        });
        if (!cancelled) setPremiumState(fresh);
      } catch {
        // ignore offline sync errors
      }
    };
    void silentSync(0);
    const intervalId = window.setInterval(() => {
      if (!document.hidden) void silentSync(14 * 60 * 1000);
    }, 15 * 60 * 1000);
    const onWake = () => {
      if (!document.hidden) void silentSync(5 * 60 * 1000);
    };
    window.addEventListener("focus", onWake);
    document.addEventListener("visibilitychange", onWake);
    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
      window.removeEventListener("focus", onWake);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [hasAnyPremiumSub]);

  // Profiles display logic:
  // Convert active Premium subscription profiles (safe redacted metadata) into main list entries
  const premiumDisplayProfiles: VpnProfile[] = useMemo(() => {
    if (premiumState.status !== "active" || !(premiumState.safe_profiles || []).length) {
      return [];
    }
    const serverPingById: Record<string, number | null | undefined> = {};
    for (const s of premiumState.servers || []) {
      serverPingById[s.id] = s.ping_ms;
    }
    const ccToFlag = (code: string) => {
      const clean = (code || "").trim().toUpperCase();
      if (clean.length !== 2 || !/^[A-Z]{2}$/.test(clean)) return "🌐";
      return String.fromCodePoint(
        0x1f1e6 + (clean.charCodeAt(0) - 65),
        0x1f1e6 + (clean.charCodeAt(1) - 65)
      );
    };
    return (premiumState.safe_profiles || []).map((sp) => {
      const flag = sp.country_code ? `${ccToFlag(sp.country_code)} ` : "";
      const locTitle = sp.country_name
        ? `${flag}${sp.country_name}${sp.city ? ` • ${sp.city}` : ""}`
        : sp.name || "NeuroVeil Premium";
      const rawProto = (sp.protocol || "veil").trim().toLowerCase();
      const normProto = (rawProto === "hydra" ? "enigma_v2" : rawProto) as VpnProfile["protocol"];
      return {
        id: sp.id,
        name: locTitle,
        protocol: normProto,
        server: "NeuroVeil Premium",
        port: 0,
        sni: "",
        insecure: false,
        password: "",
        up_mbps: 100,
        down_mbps: 100,
        uri: "",
        ping_ms: serverPingById[sp.server_id] ?? null,
        pinned_on_pc: true,
        is_premium: true,
        premium_server_id: sp.server_id,
        premium_country_code: sp.country_code,
        premium_country_name: sp.country_name,
        premium_city: sp.city,
      };
    });
  }, [premiumState.status, premiumState.safe_profiles, premiumState.servers]);

  // PC dashboard and routing tabs show activated Premium protocols + profiles designated for this PC
  const dashboardProfiles = useMemo(
    () => profiles.filter((p) => p.pinned_on_pc !== false),
    [profiles]
  );
  const effectiveDashboardProfiles = useMemo(
    () => (dashboardProfiles.length > 0 ? dashboardProfiles : profiles),
    [dashboardProfiles, profiles]
  );
  const visibleDashboardProfiles = useMemo(
    () => [...premiumDisplayProfiles, ...effectiveDashboardProfiles],
    [premiumDisplayProfiles, effectiveDashboardProfiles]
  );
  const visibleClientProfiles = visibleDashboardProfiles;
  const allSelectableProfiles = useMemo(
    () => [...premiumDisplayProfiles, ...profiles],
    [premiumDisplayProfiles, profiles]
  );
  const totalVisibleTunnelCount = visibleDashboardProfiles.length;

  const selectedProfile = useMemo(
    () =>
      visibleDashboardProfiles.find((p) => p.id === selectedProfileId) ||
      allSelectableProfiles.find((p) => p.id === selectedProfileId) ||
      visibleDashboardProfiles[0] ||
      allSelectableProfiles[0] ||
      null,
    [visibleDashboardProfiles, allSelectableProfiles, selectedProfileId]
  );

  const activePremiumSubForMenu = useMemo(() => {
    const subs = premiumState.subscriptions || [];
    const activeSubs = subs.filter((s) => s.status === "active");
    if (activeSubs.length === 0) return null;

    const findSubByProfileId = (pid?: string | null) => {
      if (!pid) return null;
      return (
        activeSubs.find(
          (s) =>
            (s.safe_profiles || []).some((sp) => sp.id === pid) ||
            (s.id && pid.startsWith(`${s.id}_`))
        ) || null
      );
    };

    const bySelected = findSubByProfileId(selectedProfile?.id || selectedProfileId);
    if (bySelected) return bySelected;

    if (status.connected || status.is_connecting) {
      const byConnected = findSubByProfileId(status.active_profile_id);
      if (byConnected) return byConnected;
    }

    let best = activeSubs[0];
    for (const s of activeSubs) {
      if ((s.expires_ts || 0) > (best.expires_ts || 0)) best = s;
    }
    return best;
  }, [
    premiumState.subscriptions,
    selectedProfile?.id,
    selectedProfileId,
    status.connected,
    status.is_connecting,
    status.active_profile_id,
  ]);

  const livePremiumDaysLeft = useMemo(() => {
    const computeDays = (expiresTs: number | undefined, fallbackDays: number) =>
      expiresTs && expiresTs > 0
        ? expiresTs > clockNowSec
          ? Math.max(0, Math.floor((expiresTs - clockNowSec + 86399) / 86400))
          : 0
        : fallbackDays || 0;

    if (activePremiumSubForMenu) {
      return computeDays(activePremiumSubForMenu.expires_ts, activePremiumSubForMenu.days_left);
    }
    return computeDays(premiumState.expires_ts, premiumState.days_left);
  }, [activePremiumSubForMenu, premiumState.expires_ts, premiumState.days_left, clockNowSec]);

  const livePremiumBadgeText = useMemo(() => {
    if (activePremiumSubForMenu?.is_trial) {
      const remSec = Math.max(0, (activePremiumSubForMenu.expires_ts || 0) - clockNowSec);
      const hrs = Math.floor(remSec / 3600);
      const mins = Math.max(1, Math.ceil((remSec % 3600) / 60));
      if (hrs > 0) {
        return language === "en" ? `${hrs}h` : `${hrs}ч`;
      }
      return language === "en" ? `${mins}m` : `${mins}м`;
    }
    return `${livePremiumDaysLeft}${language === "en" ? "d" : "д"}`;
  }, [activePremiumSubForMenu, clockNowSec, livePremiumDaysLeft, language]);

  const hasTunnelsOrVps =
    visibleDashboardProfiles.length > 0 ||
    Boolean(vpsCreds.host && vpsCreds.host.trim().length > 0) ||
    isVpsAdmin;

  const handlePinProfileOnPc = async (profileId: string) => {
    const prof =
      syncedServerProfiles.find((p) => p.id === profileId) ||
      profiles.find((p) => p.id === profileId);
    if (!prof) return;
    const updated: VpnProfile = { ...prof, pinned_on_pc: true };
    try {
      const updatedList = await invoke<VpnProfile[]>("add_or_update_profile", {
        profile: updated,
      });
      setProfiles(updatedList);
      showNotice(
        "success",
        isMobilePlatform
          ? `Профиль «${prof.name}» добавлен в список`
          : `Профиль «${prof.name}» добавлен на этот ПК`
      );
    } catch (e: any) {
      console.error(e);
    }
  };

  const handlePinMultiGroupOnPc = async (items: VpnProfile[], groupName: string) => {
    try {
      let latestList: VpnProfile[] | null = null;
      for (const item of items) {
        latestList = await invoke<VpnProfile[]>("add_or_update_profile", {
          profile: { ...item, pinned_on_pc: true },
        });
      }
      if (latestList) {
        setProfiles(latestList);
      }
      showNotice(
        "success",
        isMobilePlatform
          ? `Мульти-протокол «${groupName}» (${items.length} шт.) добавлен в список`
          : `Мульти-протокол «${groupName}» (${items.length} шт.) добавлен на этот ПК`
      );
    } catch (e: any) {
      showNotice("error", String(e));
    }
  };

  const switchRoutingProfile = (profileId: string) => {
    setRoutingProfileId(profileId);
  };

  const validateProfileBeforeConnect = (target: VpnProfile): boolean => {
    // Premium profiles store credentials securely inside Rust; skip frontend field checks
    if (target.is_premium) return true;
    if (
      target.protocol === "amneziawg" ||
      target.protocol === "awg_quic" ||
      target.protocol === "awg_vless" ||
      target.protocol === "awg2" ||
      target.protocol === "wireguard" ||
      isEnigmaKeybookProtocol(target.protocol)
    ) {
      const privKey = (target.awg_private_key || target.password || "").trim();
      if (!privKey) {
        showNotice(
          "error",
          isEnigmaKeybookProtocol(target.protocol)
            ? "В профиле Hydra v2 отсутствует приватный ключ (Private Key). Откройте настройки (✏️)."
            : target.protocol === "wireguard"
            ? "В профиле WireGuard отсутствует приватный ключ (Private Key). Введите ключ в настройках профиля (✏️) или выберите файл .conf."
            : "В профиле Amnezia отсутствует приватный ключ (Private Key). Введите ключ в настройках профиля (✏️) или выберите файл .conf."
        );
        handleOpenEditModal(target);
        return false;
      }
      if (
        isEnigmaKeybookProtocol(target.protocol) &&
        !(target.enigma_keybook || target.enigma_key_path || "").trim()
      ) {
        showNotice(
          "error",
          "В профиле Hydra v2 отсутствует файл чтения (.nvkey). Импортируйте .nvkey в настройках профиля (✏️)."
        );
        handleOpenEditModal(target);
        return false;
      }
    }
    return true;
  };

  const handleQuickSwitchProfile = async (profileId: string) => {
    setSelectedProfileId(profileId);
    setRoutingProfileId(profileId);
    void invoke("select_profile", { profileId }).catch(() => {});
    const target = allSelectableProfiles.find((p) => p.id === profileId);

    if (
      status.connected &&
      !connecting &&
      !disconnecting &&
      !reconnectCooldown &&
      !toggleBusyRef.current &&
      status.active_profile_id !== profileId
    ) {
      if (target && !validateProfileBeforeConnect(target)) {
        return;
      }
      toggleBusyRef.current = true;
      const attemptGen = ++connectAttemptGenRef.current;
      setConnecting(true);
      try {
        const isPremTarget = Boolean(
          target?.is_premium ||
            (premiumState.safe_profiles || []).some((p) => p.id === profileId)
        );
        const st = isPremTarget
          ? await invoke<VpnStatus>("premium_connect", {
              profileId,
              mode: routing.mode,
              splitTunneling: routing.split_tunneling,
            })
          : await invoke<VpnStatus>("connect_vpn", {
              profileId,
              mode: routing.mode,
              splitTunneling: routing.split_tunneling,
              preserveListenPort: true,
            });
        if (attemptGen !== connectAttemptGenRef.current) {
          return;
        }
        applyStatusUpdate(st);
        if (!st.connected) {
          if (st.is_connecting) {
            showNotice("info", `Переключение на ${target?.name || "профиль"}...`);
          } else {
            showNotice("error", `Не удалось переключиться на ${target?.name || "профиль"}`);
          }
        } else {
          showNotice(
            st.is_handshaking ? "info" : "success",
            st.active_listen_port
              ? `Переключено на ${target?.name || "профиль"} (ListenPort: ${st.active_listen_port})`
              : `Переключено на ${target?.name || "профиль"}`
          );
        }
      } catch (err: any) {
        if (attemptGen === connectAttemptGenRef.current) {
          showNotice("error", String(err));
        }
      } finally {
        if (attemptGen === connectAttemptGenRef.current) {
          setConnecting(false);
        }
        toggleBusyRef.current = false;
      }
    }
  };

  const [winpkStatus, setWinpkStatus] = useState<WinpkFilterStatus | null>(null);
  const [winpkChecking, setWinpkChecking] = useState(false);
  const [winpkDownloading, setWinpkDownloading] = useState(false);
  const [winpkProgress, setWinpkProgress] = useState<WinpkFilterDownloadProgress | null>(null);

  useEffect(() => {
    if (isMobilePlatform) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<WinpkFilterDownloadProgress>("winpkfilter-download-progress", (ev) => {
      if (!cancelled) setWinpkProgress(ev.payload);
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [isMobilePlatform]);

  const handleDownloadWinpkFilter = async () => {
    if (isMobilePlatform || winpkDownloading) return;
    setWinpkDownloading(true);
    setWinpkProgress({
      phase: "checking",
      version: "",
      file_name: "",
      downloaded: 0,
      total: 0,
      percent: 0,
      message: "Поиск последнего релиза WinpkFilter на GitHub…",
    });
    try {
      const res = await invoke<{
        version: string;
        file_name: string;
        sha256_verified: boolean;
      }>("download_winpkfilter_driver_cmd");
      showNotice(
        "success",
        `Установщик ${res.file_name} (${res.version}) скачан и запущен${
          res.sha256_verified ? " (SHA-256 проверен)" : ""
        }. После установки нажмите «Проверить».`
      );
    } catch (err: any) {
      setWinpkProgress({
        phase: "error",
        version: "",
        file_name: "",
        downloaded: 0,
        total: 0,
        percent: 0,
        message: String(err),
      });
      showNotice("error", `Не удалось скачать WinpkFilter: ${String(err)}`);
    } finally {
      setWinpkDownloading(false);
    }
  };

  const checkWinpkFilterStatus = async (silent = false) => {
    if (isMobilePlatform) return;
    setWinpkChecking(true);
    try {
      const res = await invoke<WinpkFilterStatus>("check_winpkfilter_status_cmd");
      setWinpkStatus(res);
    } catch (err: any) {
      if (!silent) {
        showNotice("error", `Не удалось проверить WinpkFilter: ${String(err)}`);
      }
    } finally {
      setWinpkChecking(false);
    }
  };

  useEffect(() => {
    if (!isMobilePlatform && !initialDesktopPopupModeRef.current && routing.mode === "winpkfilter") {
      void checkWinpkFilterStatus(true);
    }
  }, [isMobilePlatform, routing.mode]);

  const handleQuickSwitchMode = async (newMode: "tun" | "system_proxy" | "winpkfilter") => {
    if (toggleBusyRef.current) return;
    toggleBusyRef.current = true;
    const prevMode = routing.mode;
    setRouting((r) => ({ ...r, mode: newMode }));
    setProfiles((prev) => prev.map((p) => (p.routing ? { ...p, routing: undefined } : p)));
    try {
      await invoke("set_network_mode", { mode: newMode });
    } catch (err: any) {
      setRouting((r) => ({ ...r, mode: prevMode }));
      showNotice("error", `Не удалось сохранить режим сети: ${String(err)}`);
      toggleBusyRef.current = false;
      return;
    }
    const modeLabel =
      newMode === "tun"
        ? "TUN (Весь ПК)"
        : newMode === "winpkfilter"
        ? "WinpkFilter (по приложениям)"
        : "System Proxy";
    try {
      const reconnectPid = status.active_profile_id || selectedProfile?.id;
      if (status.connected && !connecting && reconnectPid) {
        const myGen = ++connectAttemptGenRef.current;
        setConnecting(true);
        try {
          const isPremRec = (premiumState.safe_profiles || []).some((p) => p.id === reconnectPid);
          const st = isPremRec
            ? await invoke<VpnStatus>("premium_connect", {
                profileId: reconnectPid,
                mode: newMode,
                splitTunneling: routing.split_tunneling,
              })
            : await invoke<VpnStatus>("connect_vpn", {
                profileId: reconnectPid,
                mode: newMode,
                splitTunneling: routing.split_tunneling,
                preserveListenPort: true,
              });
          if (connectAttemptGenRef.current === myGen) {
            applyStatusUpdate(st);
            showNotice("info", `Режим переключен: ${modeLabel}`);
          }
        } catch (err: any) {
          if (connectAttemptGenRef.current === myGen) {
            showNotice("error", String(err));
          }
        } finally {
          if (connectAttemptGenRef.current === myGen) {
            setConnecting(false);
          }
        }
      } else {
        showNotice("info", `Режим сети установлен: ${modeLabel}`);
      }
    } finally {
      toggleBusyRef.current = false;
    }
  };

  const handleToggleSplitForProfile = async () => {
    if (toggleBusyRef.current) return;
    toggleBusyRef.current = true;
    const prevRouting = routing;
    const nextSplit = !routing.split_tunneling;
    const targetPid = routingProfileId || selectedProfileId || profiles[0]?.id;
    const nextRouting: RoutingConfig = {
      ...routing,
      split_tunneling: nextSplit,
      direct_domains: parseRoutingListText(directDomainsText),
      proxy_domains: parseRoutingListText(proxyDomainsText),
      direct_ips: parseRoutingListText(directIpsText),
      proxy_ips: parseRoutingListText(proxyIpsText),
      direct_processes: directProcessesList,
      proxy_processes: proxyProcessesList,
    };
    setRouting(nextRouting);
    try {
      const saved = await invoke<RoutingConfig>("save_routing_config", {
        routing: nextRouting,
        profileId: targetPid || null,
      });
      setProfiles((prev) => prev.map((p) => (p.routing ? { ...p, routing: undefined } : p)));
      if (status.connected && selectedProfile) {
        const myGen = ++connectAttemptGenRef.current;
        const activePid = status.active_profile_id || selectedProfile.id;
        const isPremActive = (premiumState.safe_profiles || []).some(
          (p) => p.id === activePid
        );
        const st = isPremActive
          ? await invoke<VpnStatus>("premium_connect", {
              profileId: activePid,
              mode: saved.mode,
              splitTunneling: saved.split_tunneling,
            })
          : await invoke<VpnStatus>("connect_vpn", {
              profileId: activePid,
              mode: saved.mode,
              splitTunneling: saved.split_tunneling,
              preserveListenPort: true,
            });
        if (connectAttemptGenRef.current === myGen) {
          applyStatusUpdate(st);
          showNotice(
            "info",
            nextSplit
              ? "Раздельное туннелирование включено"
              : "Раздельное туннелирование выключено (весь трафик через VPN)"
          );
        }
      } else {
        showNotice(
          "info",
          nextSplit
            ? "Раздельное туннелирование включено"
            : "Раздельное туннелирование выключено"
        );
      }
    } catch (err: any) {
      setRouting(prevRouting);
      showNotice("error", String(err));
    } finally {
      toggleBusyRef.current = false;
    }
  };

  const handleExportCoreLogs = async () => {
    try {
      const savedPath = await invoke<string | null>("export_core_logs_to_file");
      if (savedPath) {
        showNotice("success", `Журнал ядра успешно сохранен в файл:\n${savedPath}`);
      }
    } catch (err: any) {
      showNotice("error", `Ошибка экспорта журнала: ${String(err)}`);
    }
  };

  // Actions
  const handleToggleConnect = async () => {
    if (disconnecting || reconnectCooldown) return;

    const shouldCancelOrDisconnect =
      connecting || status.connected || Boolean(status.is_connecting);

    if (!shouldCancelOrDisconnect && toggleBusyRef.current) return;

    if (shouldCancelOrDisconnect) {
      const wasConnected = status.connected;
      connectAttemptGenRef.current += 1;
      setConnecting(false);
      setDisconnecting(true);
      try {
        setReconnectCooldown(true);
        setTimeout(() => setReconnectCooldown(false), wasConnected ? 2000 : 1200);
        const st = await invoke<VpnStatus>("disconnect_vpn");
        applyStatusUpdate(st);
        showNotice(
          "info",
          wasConnected
            ? "VPN отключен. Защитная пауза WireGuard (2 сек)..."
            : "Подключение отменено."
        );
      } catch (err: any) {
        showNotice("error", String(err));
      } finally {
        setDisconnecting(false);
      }
      return;
    }

    toggleBusyRef.current = true;
    const myGen = ++connectAttemptGenRef.current;
    setConnecting(true);
    try {
      if (!selectedProfile) {
        showNotice(
          "error",
          "Сначала добавьте профиль или разверните VPN на своем VPS во вкладке «VPS Автодеплой»"
        );
        setActiveTab("vps");
        return;
      }
      if (!validateProfileBeforeConnect(selectedProfile)) {
        return;
      }
      if (!isMobilePlatformRef.current && !killExternalVpnOnConnect) {
        try {
          const ext = await invoke<ExternalVpnReport>("detect_external_vpn");
          setExternalVpn(ext);
          if (ext.detected && ext.message) {
            setDismissedExternalVpnSig("");
            showNotice("info", ext.message);
          }
        } catch {}
      }
      const isPremSelected = Boolean(
        selectedProfile.is_premium ||
          (premiumState.safe_profiles || []).some((p) => p.id === selectedProfile.id)
      );
      const st = isPremSelected
        ? await invoke<VpnStatus>("premium_connect", {
            profileId: selectedProfile.id,
            mode: routing.mode,
            splitTunneling: routing.split_tunneling,
          })
        : await invoke<VpnStatus>("connect_vpn", {
            profileId: selectedProfile.id,
            mode: routing.mode,
            splitTunneling: routing.split_tunneling,
            preserveListenPort: true,
          });
      if (connectAttemptGenRef.current !== myGen) return;
      applyStatusUpdate(st);
      if (!isMobilePlatformRef.current && killExternalVpnOnConnect) {
        invoke<ExternalVpnReport>("detect_external_vpn")
          .then((rep) => setExternalVpn(rep))
          .catch(() => {});
      }
      const lpSuffix = st.active_listen_port
        ? ` (ListenPort: ${st.active_listen_port})`
        : st.active_port
        ? ` (Порт: ${st.active_port})`
        : "";
      if (!st.connected) {
        if (st.is_connecting) {
          showNotice("info", `Запуск туннеля ${selectedProfile.name}${lpSuffix}...`);
        } else {
          showNotice("error", `Не удалось запустить туннель ${selectedProfile.name}`);
        }
      } else if (st.is_handshaking) {
        showNotice("info", `Запуск туннеля ${selectedProfile.name}${lpSuffix}. Ожидание рукопожатия WireGuard...`);
      } else {
        showNotice("success", `Подключено к ${selectedProfile.name}${lpSuffix}`);
      }
    } catch (err: any) {
      if (connectAttemptGenRef.current === myGen) {
        showNotice("error", String(err));
      }
    } finally {
      toggleBusyRef.current = false;
      if (connectAttemptGenRef.current === myGen) {
        setConnecting(false);
      }
    }
  };

  const handleDownloadCore = async () => {
    if (downloadingCore) return;
    setDownloadingCore(true);
    showNotice("info", "Скачивание официального ядра sing-box с GitHub...");
    try {
      const ver = await invoke<string>("download_core");
      const st = await invoke<VpnStatus>("get_vpn_status");
      setStatus(st);
      showNotice("success", `Ядро успешно установлено: ${ver}`);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setDownloadingCore(false);
    }
  };

  const hasVpsSshAuth = (creds: VpsCredentials): boolean => {
    const hasKey = Boolean(
      (creds.ssh_private_key && creds.ssh_private_key.trim().length > 0) ||
        creds.has_saved_ssh_key
    );
    if (creds.ssh_auth_mode === "key") {
      return hasKey;
    }
    return Boolean((creds.password && creds.password.trim().length > 0) || hasKey);
  };

  const handleTestMainServer = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Укажите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    setMainCheckStatus({ busy: true });
    try {
      const res = await invoke<string>("test_vps_ssh", { creds: vpsCreds });
      setMainCheckStatus({ busy: false, result: res });
      showNotice("success", `Основной VPS доступен (${res})`);
    } catch (err: any) {
      setMainCheckStatus({ busy: false, error: String(err) });
      setVpsLogs((prev) => [...prev, `[ОШИБКА ОСНОВНОГО СЕРВЕРА] ${String(err)}`]);
      showNotice("error", String(err));
    }
  };

  const handleTestSsh = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Укажите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    setVpsBusy("testing");
    try {
      const res = await invoke<string>("test_vps_ssh", { creds: vpsCreds });
      showNotice("success", `SSH ОК: ${res}`);
    } catch (err: any) {
      setVpsLogs((prev) => [...prev, `[ОШИБКА] ${String(err)}`]);
      showNotice("error", String(err));
    } finally {
      setVpsBusy("idle");
    }
  };

  const handleDeployVps = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Укажите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    if (
      vpsCreds.setup_ssh_key_on_deploy &&
      !(vpsCreds.ssh_private_key || "").trim() &&
      !vpsCreds.has_saved_ssh_key
    ) {
      showNotice("error", "Создайте или загрузите SSH-ключ перед установкой его на сервер");
      return;
    }
    const hasAnyProtocol =
      vpsCreds.deploy_vless ||
      vpsCreds.deploy_hy2 ||
      vpsCreds.deploy_awg ||
      vpsCreds.deploy_awg_vless ||
      vpsCreds.deploy_wg ||
      vpsCreds.deploy_hydra ||
      vpsCreds.deploy_veil ||
      vpsCreds.deploy_obscure;

    if (!hasAnyProtocol) {
      showNotice(
        "error",
        "Выберите хотя бы один протокол для развертывания (Veil, Obscure, Enigma v2 Hydra, VLESS, Amnezia 3.1, Гибрид AWG + Reality, WireGuard или Hysteria 2)"
      );
      return;
    }

    // Автоматическая рандомизация при каждом деплое: новые случайные порты и параметры обфускации
    const autoAwgPort = getRandomInt(21000, 55000);
    const r31 = generateRandomAwg31Params();

    const autoWgPort =
      vpsCreds.wg_port && vpsCreds.wg_port > 0 ? vpsCreds.wg_port : 51820;
    const autoHydraPort =
      vpsCreds.hydra_port && vpsCreds.hydra_port > 0 ? vpsCreds.hydra_port : 2053;
    const autoVeilPort =
      vpsCreds.veil_port && vpsCreds.veil_port > 0
        ? vpsCreds.veil_port
        : (vpsCreds.veil_domain || "").trim()
        ? 443
        : 2083;
    const autoObscurePort =
      vpsCreds.obscure_port && vpsCreds.obscure_port > 0
        ? vpsCreds.obscure_port
        : (vpsCreds.veil_domain || "").trim() || (vpsCreds.obscure_relay_url || "").trim()
        ? 443
        : 2087;

    const deployedCreds: VpsCredentials = {
      ...vpsCreds,
      deploy_ss: false,
      deploy_ssh: false,
      deploy_vless_ws: false,
      deploy_webrtc: false,
      deploy_tuic: false,
      deploy_awg2: false,
      deploy_shadowtls: false,
      deploy_awg_quic: false,
      deploy_awg_vless: vpsCreds.deploy_awg_vless ?? true,
      deploy_wg: vpsCreds.deploy_wg ?? false,
      deploy_enigma: false,
      deploy_hydra: vpsCreds.deploy_hydra ?? true,
      deploy_veil: vpsCreds.deploy_veil ?? true,
      deploy_obscure: vpsCreds.deploy_obscure ?? true,
      wg_port: autoWgPort,
      hydra_port: autoHydraPort,
      hydra_sni: (vpsCreds.hydra_sni || vpsCreds.reality_sni || "www.microsoft.com").trim(),
      hydra_relay_url: (vpsCreds.hydra_relay_url || "").trim(),
      veil_port: autoVeilPort,
      veil_sni: (vpsCreds.veil_sni || "www.microsoft.com").trim(),
      veil_domain: (vpsCreds.veil_domain || "").trim(),
      veil_facade_url: (vpsCreds.veil_facade_url || "").trim(),
      veil_quic_obfs: Boolean(vpsCreds.veil_quic_obfs),
      obscure_port: autoObscurePort,
      obscure_sni: (vpsCreds.obscure_sni || "www.microsoft.com").trim(),
      obscure_mode: vpsCreds.obscure_mode === "split" ? "split" : "h2",
      obscure_relay_url: (vpsCreds.obscure_relay_url || "").trim(),
      use_ipv6: Boolean(vpsCreds.use_ipv6),
      ipv6_host: (vpsCreds.ipv6_host || "").trim(),
      enable_ipv6_tunnel: vpsCreds.enable_ipv6_tunnel ?? true,
      enable_ufw: vpsCreds.enable_ufw ?? true,
      block_ru_on_vps: Boolean(vpsCreds.block_ru_on_vps),
      ssh_auth_mode: vpsCreds.ssh_auth_mode === "key" ? "key" : "password",
      ssh_private_key: (vpsCreds.ssh_private_key || "").trim(),
      ssh_key_passphrase: vpsCreds.ssh_key_passphrase || "",
      setup_ssh_key_on_deploy: Boolean(vpsCreds.setup_ssh_key_on_deploy),
      disable_ssh_password_auth: Boolean(vpsCreds.setup_ssh_key_on_deploy && vpsCreds.disable_ssh_password_auth),
      ...r31,
      awg_port: autoAwgPort,
      awg_disable_cookies: vpsCreds.awg_disable_cookies ?? true,
      awg_random_trailers: vpsCreds.awg_random_trailers ?? true,
      awg_port_probing: vpsCreds.awg_port_probing ?? true,
    };
    setVpsCreds(deployedCreds);

    setVpsBusy("deploying");
    const logMessages = [
      `[Авто-рандомизация] Сгенерирован порт Amnezia 3.1 (UDP ${autoAwgPort}), 32-битные заголовки H1-H4 (${r31.awg_h1}..${r31.awg_h4}) и непересекающиеся сдвиги S1/S2 (${r31.awg_s1}/${r31.awg_s2}).`,
    ];
    if (deployedCreds.deploy_wg) {
      logMessages.push(`[WireGuard] Выбран стандартный UDP порт ${autoWgPort} (чистый WireGuard, MTU 1420, PersistentKeepalive 25).`);
    }
    if (deployedCreds.deploy_hydra) {
      logMessages.push(`[Enigma v2 Hydra] Выбран TLS 1.3 порт TCP ${autoHydraPort} (SNI: ${deployedCreds.hydra_sni}, микро-потоки + книга .nvkey).`);
    }
    if (deployedCreds.deploy_veil) {
      logMessages.push(`[Veil Hybrid] Выбран порт UDP+TCP ${autoVeilPort} (QUIC/H3 BBR + авто-фоллбэк TLS 1.3 HTTP/2, SNI: ${deployedCreds.veil_sni}, HTTPS-фасад).`);
    }
    if (deployedCreds.deploy_obscure) {
      logMessages.push(`[Obscure Stealth] Выбран порт TCP ${autoObscurePort} (режим: ${deployedCreds.obscure_mode === "split" ? "Split-HTTP <10 КБ" : "TLS/H2 Multiplex"}, SNI: ${deployedCreds.obscure_sni}).`);
    }
    if (deployedCreds.use_ipv6) {
      logMessages.push(`[IPv6] Конфиги будут создаваться с IPv6 адресом сервера${deployedCreds.ipv6_host ? ` (${deployedCreds.ipv6_host})` : " (автоопределение на VPS)"}.`);
    }
    if (deployedCreds.enable_ufw) {
      logMessages.push(`[UFW] Автоматический фаервол закроет все входящие порты, кроме SSH и активных портов VPN.`);
    }
    if (deployedCreds.block_ru_on_vps) {
      logMessages.push(`[Фильтр трафика] На VPS будет включён серверный фильтр исходящего трафика (ipset/iptables + GeoIP + домены).`);
    }
    if (deployedCreds.setup_ssh_key_on_deploy) {
      logMessages.push(
        deployedCreds.disable_ssh_password_auth
          ? `[SSH-ключ] На VPS будет установлен SSH-ключ, выполнен контрольный вход и отключён вход по паролю.`
          : `[SSH-ключ] На VPS будет установлен SSH-ключ и выполнен контрольный вход.`
      );
    }
    setVpsLogs((prev) => [
      ...prev,
      ...logMessages,
    ]);
    try {
      const res = await invoke<DeployResult>("deploy_vps_server", { creds: deployedCreds });
      setVpsCreds((prev) => ({
        ...prev,
        ssh_port: res.new_ssh_port ?? prev.ssh_port,
        ssh_auth_mode:
          deployedCreds.setup_ssh_key_on_deploy && deployedCreds.disable_ssh_password_auth
            ? "key"
            : prev.ssh_auth_mode,
      }));
      const appState = await invoke<AppPersistentState>("get_app_state");
      setProfiles(appState.profiles);
      if (appState.selected_profile_id) {
        setSelectedProfileId(appState.selected_profile_id);
      }
      showNotice("success", res.message);
    } catch (err: any) {
      setVpsLogs((prev) => [...prev, `[ОШИБКА РАЗВЕРТЫВАНИЯ] ${String(err)}`]);
      showNotice("error", String(err));
    } finally {
      setVpsBusy("idle");
    }
  };

  const handleCleanVps = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Укажите IP-адрес сервера и пароль или SSH-ключ для очистки");
      return;
    }
    setVpsBusy("cleaning");
    try {
      const msg = await invoke<string>("clean_vps_server", { creds: vpsCreds });
      showNotice("success", msg);
    } catch (err: any) {
      setVpsLogs((prev) => [...prev, `[ОШИБКА ОЧИСТКИ] ${String(err)}`]);
      showNotice("error", String(err));
    } finally {
      setVpsBusy("idle");
    }
  };
  const handleCleanVpsRef = useRef(handleCleanVps);
  handleCleanVpsRef.current = handleCleanVps;

  const handleFormatVpsFromAdmin = async (alsoRemoveLocalProfiles: boolean): Promise<boolean> => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Укажите IP-адрес сервера и пароль или SSH-ключ");
      return false;
    }
    setVpsFormatting(true);
    setVpsLiveMonitor(false);
    void invoke("stop_vps_live_traffic_cmd").catch(() => {});
    try {
      const normSrv = (v?: string | null) =>
        (v || "").trim().replace(/^\[|\]$/g, "").toLowerCase();
      const stateSnap = await invoke<AppPersistentState>("get_app_state").catch(() => null);
      const currentProfiles = stateSnap?.profiles ?? profiles;
      const vpsContainerIds = new Set(
        vpsContainers.map((c) => c.id).filter(Boolean)
      );
      const hostCandidates = new Set(
        [
          vpsCreds.host,
          vpsDetectedIpv4,
          vpsDetectedIpv6,
          ...syncedServerProfiles.map((p) => p.server),
        ]
          .map((v) => normSrv(v))
          .filter(Boolean)
      );
      const isProfileOnThisVps = (p: VpnProfile) =>
        (p.container_id ? vpsContainerIds.has(p.container_id) : false) ||
        hostCandidates.has(normSrv(p.server));

      // Disconnect active VPN first if either the active profile or Bridge entry hop runs on this VPS
      // so SSH cleanup & post-format refresh never route through a tunnel being torn down.
      try {
        const liveSt = await invoke<VpnStatus>("get_vpn_status");
        if (liveSt.connected) {
          const activeIds = [liveSt.active_profile_id, liveSt.bridge_entry_profile_id].filter(
            (id): id is string => Boolean(id)
          );
          const usesThisVps = activeIds.some((id) => {
            const prof = currentProfiles.find((p) => p.id === id);
            return prof ? isProfileOnThisVps(prof) : false;
          });
          if (usesThisVps) {
            const disconnectedSt = await invoke<VpnStatus>("disconnect_vpn");
            applyStatusUpdate(disconnectedSt);
          }
        }
      } catch {}

      await invoke<string>("clean_vps_server", { creds: vpsCreds });

      let removedLocalCount = 0;
      if (alsoRemoveLocalProfiles) {
        const toDelete = currentProfiles.filter(
          (p) => !p.is_premium && isProfileOnThisVps(p)
        );
        for (const prof of toDelete) {
          try {
            await invoke("delete_profile", { id: prof.id });
            removedLocalCount += 1;
          } catch {}
        }
        if (removedLocalCount > 0) {
          const fresh = await invoke<AppPersistentState>("get_app_state");
          setProfiles(fresh.profiles);
          if (fresh.selected_profile_id !== undefined) {
            setSelectedProfileId(fresh.selected_profile_id || "");
          }
        }
      }

      setVpsContainers([]);
      setSelectedAdminContainerId("");
      setSyncedServerProfiles([]);
      setVpsMultiGroups([]);
      setLastCreatedKeys(null);
      setVpsFilterStatus(null);
      setVpsFilterCheckResult(null);
      setConfirmDeleteContainerId(null);
      setExpandedMultiGroupIds([]);
      setVpsUfwEnabled(false);
      setVpsAntiSleepEnabled(false);
      setVpsBlockRuEnabled(false);
      setVpsAdminView("containers");
      await handleLoginVpsAdmin(true);
      showNotice(
        "success",
        removedLocalCount > 0
          ? `VPS отформатирован до состояния нового! Также удалено локальных профилей: ${removedLocalCount}.`
          : "VPS отформатирован до состояния нового — все VPN-контейнеры, ключи и правила удалены."
      );
      return true;
    } catch (err: any) {
      showNotice("error", `Ошибка форматирования VPS: ${String(err)}`);
      return false;
    } finally {
      setVpsFormatting(false);
    }
  };

  const handleVerifyKeyInput = async (raw?: string): Promise<ProfileKeyVerificationResult | null> => {
    const candidate = (raw ?? uriInput).trim();
    if (!candidate) {
      setKeyVerifyResult({
        format_ok: false,
        format_error: "Вставьте ссылку-ключ или текст конфигурации.",
        all_credentials_ok: false,
        any_reachable: false,
        all_reachable: false,
        items: [],
      });
      return null;
    }
    setKeyVerifyBusy(true);
    try {
      const res = await invoke<ProfileKeyVerificationResult>("verify_profile_key", {
        uri: candidate,
      });
      setKeyVerifyResult(res);
      return res;
    } catch (err: any) {
      const fallback: ProfileKeyVerificationResult = {
        format_ok: false,
        format_error: String(err),
        all_credentials_ok: false,
        any_reachable: false,
        all_reachable: false,
        items: [],
      };
      setKeyVerifyResult(fallback);
      return fallback;
    } finally {
      setKeyVerifyBusy(false);
    }
  };

  const handleImportUri = async () => {
    if (importingUriRef.current) return;
    const raw = uriInput.trim();
    if (!raw) {
      showNotice("error", "Вставьте ссылку-ключ или текст конфигурации");
      return;
    }
    importingUriRef.current = true;
    setImportingUri(true);
    try {
      // Always verify syntax & required parameters before importing
      const check = await handleVerifyKeyInput(raw);
      if (check && (!check.format_ok || !check.all_credentials_ok)) {
        showNotice(
          "error",
          check.format_error ||
            check.items.find((i) => !i.credentials_ok)?.credentials_error ||
            "Ключ не прошёл проверку. Исправьте ошибки и попробуйте снова."
        );
        return;
      }

      const created = await invoke<VpnProfile[]>("import_profile_uri", { uri: raw });
      const appState = await invoke<AppPersistentState>("get_app_state");
      setProfiles(appState.profiles);
      if (created.length > 0) {
        setSelectedProfileId(created[0].id);
      }
      setUriInput("");
      setKeyVerifyResult(null);
      if (created.length === 1) {
        showNotice(
          "success",
          check && !check.any_reachable
            ? `Профиль «${created[0].name}» импортирован (сервер сейчас не ответил)`
            : `Профиль «${created[0].name}» проверен и импортирован`
        );
      } else if (created.length > 1) {
        const gName = created[0].multi_group_name || "Мульти-протокол";
        showNotice(
          "success",
          `Мульти-протокол «${gName}» (${created.length} шт.) успешно импортирован!`
        );
      }
      if (created.length > 0 && popupParamsRef.current.mode === "key") {
        await closePopupWindow();
      }
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      importingUriRef.current = false;
      setImportingUri(false);
    }
  };

  const handlePickConfigFile = async () => {
    try {
      const created = await invoke<VpnProfile[]>("pick_config_file_and_import");
      if (created && created.length > 0) {
        const appState = await invoke<AppPersistentState>("get_app_state");
        setProfiles(appState.profiles);
        if (appState.premium) {
          setPremiumState(appState.premium);
        }
        setSelectedProfileId(created[0].id);
        if (created.length === 1) {
          showNotice(
            "success",
            `Конфигурация «${created[0].name}» успешно импортирована из файла!`
          );
        } else {
          const gName = created[0].multi_group_name || "Мульти-протокол";
          showNotice(
            "success",
            `Мульти-протокол «${gName}» (${created.length} шт.) успешно импортирован из файла!`
          );
        }
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleScanQrCode = async () => {
    try {
      const created = await invoke<VpnProfile[]>("scan_qr_code_and_import");
      if (created && created.length > 0) {
        const appState = await invoke<AppPersistentState>("get_app_state");
        setProfiles(appState.profiles);
        if (appState.premium) {
          setPremiumState(appState.premium);
        }
        setSelectedProfileId(created[0].id);
        if (popupParamsRef.current.mode === "key") {
          await closePopupWindow();
        }
        const needsKeybook =
          created.length === 1 &&
          isEnigmaKeybookProtocol(created[0].protocol) &&
          !(created[0].enigma_keybook || created[0].enigma_key_path || "").trim();
        if (needsKeybook) {
          showNotice(
            "info",
            `Профиль «${created[0].name}» добавлен по QR! Осталось загрузить файл .nvkey в настройках профиля (✏️).`
          );
        } else if (created.length === 1) {
          showNotice(
            "success",
            `Профиль «${created[0].name}» успешно добавлен по QR-коду!`
          );
        } else {
          const gName = created[0].multi_group_name || "Мульти-протокол";
          showNotice(
            "success",
            `Мульти-протокол «${gName}» (${created.length} шт.) успешно добавлен по QR-коду!`
          );
        }
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleSaveManualProfile = async () => {
    if (!newProfile.server.trim() || !newProfile.password.trim()) {
      showNotice("error", "Заполните адрес сервера и пароль");
      return;
    }
    try {
      const defaultLabel = getProtocolMeta(newProfile.protocol, newProfile.awg_version).label;
      const isAwg31 =
        newProfile.protocol === "amneziawg" ||
        newProfile.protocol === "awg_quic" ||
        newProfile.protocol === "awg_vless";
      const isAwg20 = newProfile.protocol === "awg2";
      const isWg = newProfile.protocol === "wireguard";
      const isHydra = isHydraProtocol(newProfile.protocol);
      const isVeil = newProfile.protocol === "veil";
      const isObscure = newProfile.protocol === "obscure";
      const isProfileAwg = isAwg31 || isAwg20 || isWg || isHydra;
      const isUuidProto = newProfile.protocol === "vless";
      const profToSave: VpnProfile = {
        ...newProfile,
        pinned_on_pc: true,
        uuid: isUuidProto ? newProfile.uuid || newProfile.password : newProfile.uuid,
        veil_secret: isVeil || isObscure ? (newProfile.veil_secret || newProfile.password) : newProfile.veil_secret,
        veil_padding: isVeil || isObscure ? (newProfile.veil_padding ?? true) : newProfile.veil_padding,
        veil_auto_fallback: isVeil ? (newProfile.veil_auto_fallback ?? true) : newProfile.veil_auto_fallback,
        obscure_mode: isObscure ? (newProfile.obscure_mode || "h2") : newProfile.obscure_mode,
        awg_version: isAwg20 ? "2.0" : isAwg31 ? "3.1" : isWg ? undefined : newProfile.awg_version,
        awg_private_key: isProfileAwg ? (newProfile.awg_private_key || newProfile.password) : newProfile.awg_private_key,
        awg_local_address: isHydra
          ? (newProfile.awg_local_address || "10.8.8.2/24")
          : isAwg20
          ? (newProfile.awg_local_address || "10.8.1.2/24")
          : isWg
          ? (newProfile.awg_local_address || "10.8.2.2/32")
          : newProfile.awg_local_address,
        awg_hop_ports: isAwg31 ? newProfile.awg_hop_ports : undefined,
        hop_ports: isAwg31 ? (newProfile.hop_ports || newProfile.awg_hop_ports) : isAwg20 || isWg || isHydra || isVeil || isObscure ? undefined : newProfile.hop_ports,
        sni: isHydra ? (newProfile.sni || "www.microsoft.com") : isVeil || isObscure ? (newProfile.sni || "www.cloudflare.com") : newProfile.sni,
        hydra_max_chunk_kb: isHydra ? (newProfile.hydra_max_chunk_kb || 11) : newProfile.hydra_max_chunk_kb,
        hydra_pool_size: isHydra ? (newProfile.hydra_pool_size || 6) : newProfile.hydra_pool_size,
        awg_jc: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_jc,
        awg_jmin: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_jmin,
        awg_jmax: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_jmax,
        awg_s1: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_s1,
        awg_s2: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_s2,
        awg_s3: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_s3,
        awg_s4: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_s4,
        awg_h1: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_h1,
        awg_h2: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_h2,
        awg_h3: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_h3,
        awg_h4: isAwg20 || isWg || isHydra ? undefined : newProfile.awg_h4,
        awg_persistent_keepalive: isWg ? (newProfile.awg_persistent_keepalive || "25") : isAwg20 || isHydra ? undefined : newProfile.awg_persistent_keepalive,
        awg_port_probing: isAwg31 ? (newProfile.awg_port_probing ?? true) : isAwg20 || isWg || isHydra ? false : newProfile.awg_port_probing,
        name:
          newProfile.name.trim() ||
          `${defaultLabel} (${newProfile.server.trim()})`,
      };
      const updated = await invoke<VpnProfile[]>("add_or_update_profile", {
        profile: profToSave,
      });
      setProfiles(updated);
      if (!selectedProfileId && updated.length > 0) {
        setSelectedProfileId(updated[updated.length - 1].id);
      }
      setShowNewProfileForm(false);
      showNotice("success", "Профиль сохранен");
      if (popupParamsRef.current.mode === "key") {
        await closePopupWindow();
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleDownloadAwgConf = async (profile: VpnProfile) => {
    try {
      const rawName = (profile.name || "vpn").split("—")[0].split("-")[0].trim();
      const cleanName = rawName.replace(/[^\w\d_а-яА-Я]/g, "") || "vpn";
      if (isMobilePlatform) {
        const savedPath = await invoke<string | null>("export_awg_conf_file", {
          profileId: profile.id,
          profile,
          filename: `${cleanName}.conf`,
        });
        if (savedPath) {
          showNotice("success", `Конфигурация сохранена: ${savedPath}`);
        }
        return;
      }
      const conf = await invoke<string>("export_awg_conf", {
        profileId: profile.id,
        profile,
      });
      // Чистое имя устройства без черточек, дефисов и протоколов для корректного имени интерфейса WireGuard/Amnezia
      downloadTextFile(`${cleanName}.conf`, conf);
      showNotice("success", `Файл конфигурации ${cleanName}.conf для Amnezia скачан`);
    } catch (err: any) {
      showNotice("error", `Ошибка экспорта .conf: ${String(err)}`);
    }
  };

  const handleExportEnigmaKeybook = async (profile: VpnProfile) => {
    try {
      const rawName = (profile.name || "enigma").split("—")[0].split("-")[0].trim();
      const cleanName = rawName.replace(/[^\w\d_а-яА-Я]/g, "") || "enigma";
      const savedPath = await invoke<string | null>("export_enigma_keybook", {
        profileId: profile.id,
        profile,
        filename: `${cleanName}.nvkey`,
      });
      if (savedPath) {
        showNotice("success", `Файл чтения .nvkey сохранён: ${savedPath}`);
        const appState = await invoke<AppPersistentState>("get_app_state");
        setProfiles(appState.profiles);
        if (appState.premium) {
          setPremiumState(appState.premium);
        }
        if (editingProfile && editingProfile.id === profile.id) {
          const fresh = appState.profiles.find((p) => p.id === profile.id);
          if (fresh) {
            setEditingProfile(fresh);
            setEditForm({ ...fresh });
          }
        }
      }
    } catch (err: any) {
      showNotice("error", `Ошибка экспорта .nvkey: ${String(err)}`);
    }
  };

  const handleImportEnigmaKeybook = async (profileId: string) => {
    try {
      const updated = await invoke<VpnProfile | null>("pick_and_import_enigma_keybook", {
        profileId,
      });
      if (updated) {
        const appState = await invoke<AppPersistentState>("get_app_state");
        setProfiles(appState.profiles);
        if (appState.premium) {
          setPremiumState(appState.premium);
        }
        if (editingProfile && editingProfile.id === profileId) {
          setEditingProfile(updated);
          setEditForm((prev) => ({
            ...prev,
            enigma_keybook: updated.enigma_keybook,
            enigma_key_path: updated.enigma_key_path,
            uri: updated.uri,
          }));
        }
        showNotice("success", `Ключевая книга .nvkey загружена для «${updated.name}»!`);
      }
    } catch (err: any) {
      showNotice("error", `Ошибка импорта .nvkey: ${String(err)}`);
    }
  };

  const handleProbeAwgPorts = async (profileId: string) => {
    setProbingAwgId(profileId);
    try {
      const prof =
        syncedServerProfiles.find((p) => p.id === profileId) ||
        profiles.find((p) => p.id === profileId) ||
        null;
      const results = await invoke<{ port: number; reachable: boolean; latency_ms?: number; message: string }[]>("probe_awg_ports", {
        profileId,
        profile: prof,
      });
      const reachable = results.filter((r) => r.reachable);
      if (reachable.length > 0) {
        const portsList = reachable
          .slice(0, 4)
          .map((r) => (r.latency_ms != null ? `${r.port} (${r.latency_ms} мс)` : String(r.port)))
          .join(", ");
        const more = reachable.length > 4 ? ` +${reachable.length - 4}` : "";
        showNotice(
          "success",
          `Доступно ${reachable.length} из ${results.length} портов: ${portsList}${more}`
        );
      } else {
        showNotice("error", `Из ${results.length} проверенных портов ни один не ответил`);
      }
    } catch (err: any) {
      showNotice("error", `Ошибка проверки портов: ${String(err)}`);
    } finally {
      setProbingAwgId(null);
    }
  };

  const handleDeleteProfile = async (id: string, fromServerBlock?: boolean) => {
    if (deletingProfileIdsRef.current.has(id)) return;
    deletingProfileIdsRef.current.add(id);
    try {
      const prof =
        syncedServerProfiles.find((p) => p.id === id) ||
        profiles.find((p) => p.id === id);
      const shouldDeleteFromVps =
        prof &&
        isVpsAdmin &&
        vpsCreds.host.trim() &&
        hasVpsSshAuth(vpsCreds) &&
        (fromServerBlock || prof.server === vpsCreds.host.trim());

      let updated: VpnProfile[];
      if (shouldDeleteFromVps && prof) {
        showNotice("info", `Удаление «${prof.name}» с VPS сервера ${vpsCreds.host}...`);
        updated = await invoke<VpnProfile[]>("delete_vps_device_cmd", {
          creds: vpsCreds,
          profile: prof,
        });
      } else {
        updated = await invoke<VpnProfile[]>("delete_profile", { id });
      }
      setProfiles(updated);
      setSyncedServerProfiles((prev) =>
        prev.filter(
          (p) =>
            p.id !== id &&
            !(
              prof &&
              p.server === prof.server &&
              p.port === prof.port &&
              p.password === prof.password &&
              p.protocol === prof.protocol
            )
        )
      );
      if (selectedProfileId === id) {
        setSelectedProfileId(updated[0]?.id || "");
      }
      showNotice(
        "success",
        shouldDeleteFromVps
          ? `Конфигурация «${prof?.name}» удалена на сервере VPS и в приложении`
          : "Профиль удален"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      deletingProfileIdsRef.current.delete(id);
    }
  };

  const handlePingProfile = async (id: string) => {
    setPingingId(id);
    try {
      const ms = await invoke<number>("ping_profile", { id });
      setProfiles((prev) =>
        prev.map((p) => (p.id === id ? { ...p, ping_ms: ms } : p))
      );
      const premMatch = (premiumState.safe_profiles || []).find((sp) => sp.id === id);
      if (premMatch) {
        setPremiumState((prev) => ({
          ...prev,
          servers: (prev.servers || []).map((s) =>
            s.id === premMatch.server_id ? { ...s, ping_ms: ms } : s
          ),
        }));
      }
    } catch (err: any) {
      showNotice("error", `Пинг не удался: ${String(err)}`);
    } finally {
      setPingingId(null);
    }
  };

  const handleCopyUri = async (profile: VpnProfile) => {
    try {
      await navigator.clipboard.writeText(profile.uri);
      setCopiedId(profile.id);
      setTimeout(() => setCopiedId((prev) => (prev === profile.id ? null : prev)), 2000);
      showNotice("info", "Ссылка профиля скопирована в буфер обмена");
    } catch {
      showNotice("error", "Не удалось скопировать ссылку в буфер обмена");
    }
  };

  const loadQrForProfile = async (profile: VpnProfile) => {
    const myGen = ++qrLoadGenRef.current;
    try {
      let qrPayload = profile.uri;
      if (qrPayload.length > 2200 && /(?:[?&])(?:keybook|enigma_keybook|kb)=/i.test(qrPayload)) {
        const [beforeHash, hashPart] = qrPayload.split("#");
        const [basePart, queryPart] = beforeHash.split("?");
        if (queryPart) {
          const filtered = queryPart
            .split("&")
            .filter((kv) => !/^(?:keybook|enigma_keybook|kb)=/i.test(kv))
            .join("&");
          qrPayload = `${basePart}${filtered ? `?${filtered}` : ""}${hashPart ? `#${hashPart}` : ""}`;
        }
      }
      const { default: QRCode } = await import("qrcode");
      const dataUrl = await QRCode.toDataURL(qrPayload, {
        width: 280,
        margin: 2,
        color: {
          dark: "#090d16",
          light: "#ffffff",
        },
      });
      if (qrLoadGenRef.current !== myGen) return;
      setQrDataUrl(dataUrl);
      setQrModalProfile(profile);
    } catch (err: any) {
      if (qrLoadGenRef.current !== myGen) return;
      setQrModalProfile(null);
      setQrDataUrl("");
      showNotice("error", `Ошибка генерации QR-кода: ${String(err)}`);
    }
  };

  const handleOpenQrModal = async (profile: VpnProfile) => {
    try {
      await invoke("set_pending_qr_profile", { profile });
      await openPopupWindow("qr", profile.id, null);
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleExportJson = async (profile: VpnProfile) => {
    try {
      const savedPath = await invoke<string | null>("export_profile_json", {
        profileId: profile.id,
        profile,
      });
      if (savedPath) {
        showNotice("success", `Конфиг сохранен: ${savedPath}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleCopyMultiUris = async (
    items: VpnProfile[],
    groupName: string,
    keyId: string
  ) => {
    const text = items
      .map((p) => `${p.name}: ${p.uri}`)
      .filter((line) => line.trim().length > 0)
      .join("\n");
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopiedMultiId(keyId);
      setTimeout(() => setCopiedMultiId((prev) => (prev === keyId ? null : prev)), 2000);
      showNotice("success", `Скопированы ссылки (${items.length}) для «${groupName}»`);
    } catch {
      showNotice("error", "Не удалось скопировать ссылки в буфер обмена");
    }
  };

  const handleExportMultiJson = async (items: VpnProfile[], groupName: string) => {
    try {
      const savedPath = await invoke<string | null>("export_multi_profile_json", {
        profiles: items,
        groupName,
      });
      if (savedPath) {
        showNotice("success", `Мульти-протокол (.json) сохранен: ${savedPath}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleExportMultiZip = async (items: VpnProfile[], groupName: string) => {
    try {
      const savedPath = await invoke<string | null>("export_multi_profile_zip", {
        profiles: items,
        groupName,
      });
      if (savedPath) {
        showNotice("success", `Архив мульти-протокола (.zip) сохранен: ${savedPath}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleDeleteMultiGroup = async (
    groupId: string | null | undefined,
    groupName: string,
    items: VpnProfile[],
    keyId: string
  ) => {
    if (!items.length) return;
    setDeletingMultiGroupId(keyId);
    try {
      const shouldDeleteFromVps =
        isVpsAdmin && vpsCreds.host.trim().length > 0 && hasVpsSshAuth(vpsCreds);
      let updated: VpnProfile[];
      if (shouldDeleteFromVps) {
        showNotice(
          "info",
          `Удаление мульти-протокола «${groupName}» (${items.length}) с VPS ${vpsCreds.host}...`
        );
        updated = await invoke<VpnProfile[]>("delete_vps_multi_group_cmd", {
          creds: vpsCreds,
          profiles: items,
          groupId: groupId || null,
          groupName,
        });
      } else {
        updated = profiles;
        for (const item of items) {
          updated = await invoke<VpnProfile[]>("delete_profile", { id: item.id });
        }
      }
      setProfiles(updated);
      const removedIds = new Set(items.map((x) => x.id));
      setSyncedServerProfiles((prev) =>
        prev.filter((p) => {
          if (groupId && p.multi_group_id === groupId) return false;
          if (removedIds.has(p.id)) return false;
          return !items.some(
            (t) =>
              p.server === t.server &&
              p.port === t.port &&
              p.protocol === t.protocol &&
              ((t.password && p.password === t.password) || p.name === t.name)
          );
        })
      );
      if (groupId) {
        setVpsMultiGroups((prev) => prev.filter((g) => g.id !== groupId));
      }
      if (removedIds.has(selectedProfileId)) {
        setSelectedProfileId(updated[0]?.id || "");
      }
      showNotice(
        "success",
        shouldDeleteFromVps
          ? `Мульти-протокол «${groupName}» удален с VPS и в приложении`
          : `Мульти-протокол «${groupName}» удален`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setDeletingMultiGroupId(null);
    }
  };

  type VpsConfigEntry =
    | {
        kind: "multi";
        keyId: string;
        groupId: string;
        groupName: string;
        containerId?: string | null;
        profiles: VpnProfile[];
      }
    | {
        kind: "single";
        profile: VpnProfile;
      };

  const buildVpsConfigEntries = (list: VpnProfile[]): VpsConfigEntry[] => {
    const buckets = new Map<string, VpnProfile[]>();
    for (const p of list) {
      const gid = (p.multi_group_id || "").trim();
      if (!gid) continue;
      const keyId = `${p.container_id || "legacy"}::${gid}`;
      const arr = buckets.get(keyId);
      if (arr) {
        arr.push(p);
      } else {
        buckets.set(keyId, [p]);
      }
    }
    const seenGroups = new Set<string>();
    const entries: VpsConfigEntry[] = [];
    for (const p of list) {
      const gid = (p.multi_group_id || "").trim();
      const keyId = gid ? `${p.container_id || "legacy"}::${gid}` : "";
      const groupProfiles = keyId ? buckets.get(keyId) : undefined;
      if (gid && groupProfiles && groupProfiles.length >= 2) {
        if (seenGroups.has(keyId)) continue;
        seenGroups.add(keyId);
        const groupMeta = vpsMultiGroups.find((g) => g.id === gid);
        const groupName =
          groupProfiles.find((gp) => gp.multi_group_name)?.multi_group_name ||
          groupMeta?.name ||
          p.name.replace(/\s*\([^)]*\)\s*$/, "").trim() ||
          "Мультипротокол";
        entries.push({
          kind: "multi",
          keyId,
          groupId: gid,
          groupName,
          containerId: p.container_id,
          profiles: groupProfiles,
        });
      } else {
        entries.push({ kind: "single", profile: p });
      }
    }
    return entries;
  };

  const getVpsProfileStableKey = (p: VpnProfile): string =>
    [
      p.container_id || "",
      p.protocol,
      p.server,
      String(p.port),
      p.awg_local_address || p.uuid || p.password || "",
      p.name,
    ].join("|");

  const isServerProfilePinnedOnPc = (p: VpnProfile): boolean =>
    profiles.some(
      (lp) =>
        lp.pinned_on_pc !== false &&
        (lp.id === p.id ||
          (lp.server === p.server &&
            lp.port === p.port &&
            lp.protocol === p.protocol &&
            (p.awg_local_address
              ? lp.awg_local_address === p.awg_local_address
              : p.uuid
                ? lp.uuid === p.uuid
                : lp.password === p.password && lp.name === p.name)))
    );

  const isServerProfileActiveLocally = (p: VpnProfile): boolean => {
    if (!status.connected) return false;
    const activeLocal =
      profiles.find((lp) => lp.id === status.active_profile_id) ||
      profiles.find((lp) => lp.id === selectedProfileId);
    if (!activeLocal) return false;
    if (
      activeLocal.server !== p.server ||
      activeLocal.port !== p.port ||
      activeLocal.protocol !== p.protocol
    ) {
      return false;
    }
    if (p.awg_local_address) {
      return activeLocal.awg_local_address === p.awg_local_address;
    }
    if (p.uuid) {
      return activeLocal.uuid === p.uuid;
    }
    return activeLocal.password === p.password && activeLocal.name === p.name;
  };

  const getVpsKeyActivity = (p: VpnProfile) => {
    const isLocalMatch = isServerProfileActiveLocally(p);
    const liveSnap = getLiveTrafficSnapshot();
    const localBps = isLocalMatch ? (liveSnap.downSpeed || 0) + (liveSnap.upSpeed || 0) : 0;
    const serverBps = p.vps_active_bps || 0;
    const refreshBps = vpsRefreshDeltaBps[getVpsProfileStableKey(p)] || 0;
    const bps = Math.max(localBps, serverBps, refreshBps);
    const dataFlowing = Boolean(p.vps_data_flowing) || bps > 0;
    const isActive = Boolean(p.vps_is_active) || dataFlowing || isLocalMatch;
    const handshakeSecs =
      typeof p.vps_last_handshake_secs === "number" ? p.vps_last_handshake_secs : null;
    const activeConns = Math.max(p.vps_active_conns || 0, isLocalMatch ? 1 : 0);
    return { isActive, dataFlowing, bps, isLocalMatch, handshakeSecs, activeConns };
  };

  const renderVpsKeyLiveBadge = (p: VpnProfile) => {
    const act = getVpsKeyActivity(p);
    if (!act.isActive) return null;

    const tipParts: string[] = [];
    if (act.dataFlowing) {
      tipParts.push(
        act.bps >= 512
          ? `Через ключ идут данные (${formatBytes(act.bps)}/с)`
          : "Через ключ прямо сейчас идёт трафик"
      );
    } else {
      tipParts.push("Ключ подключён и активен");
    }
    if (act.handshakeSecs !== null) {
      tipParts.push(`Handshake ${act.handshakeSecs}с назад`);
    }
    if (act.activeConns > 0 && !p.awg_local_address) {
      tipParts.push(`Активных соединений на порту: ${act.activeConns}`);
    }
    if (act.isLocalMatch) {
      tipParts.push("Подключён с этого устройства");
    }

    const label = act.dataFlowing
      ? act.bps >= 512
        ? `${formatBytes(act.bps)}/с`
        : "Данные идут"
      : "Онлайн";

    return (
      <span
        className={`inline-flex items-center gap-1.5 px-2 py-0.5 rounded-full text-[10px] font-semibold shrink-0 whitespace-nowrap ${
          act.dataFlowing
            ? "bg-emerald-500/18 text-emerald-300"
            : "bg-emerald-500/12 text-emerald-300/90"
        }`}
        title={tipParts.join(" • ")}
      >
        <span className="relative flex h-2 w-2 shrink-0 items-center justify-center">
          <span
            className={`relative inline-flex rounded-full h-1.5 w-1.5 bg-emerald-400 ${
              act.dataFlowing ? "shadow-[0_0_6px_#34d399]" : ""
            }`}
          />
        </span>
        <span>{label}</span>
      </span>
    );
  };

  const handleLoginVpsAdmin = async (silent = false, credsOverride?: VpsCredentials) => {
    const activeCreds = credsOverride || vpsCreds;
    if (!activeCreds.host.trim() || !hasVpsSshAuth(activeCreds)) {
      if (!silent) {
        showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      }
      return;
    }
    if (vpsAdminRefreshInFlightRef.current) return;
    vpsAdminRefreshInFlightRef.current = true;
    setAdminLoginLoading(true);
    try {
      const adminState = await invoke<VpsAdminState>("get_vps_admin_state", {
        creds: activeCreds,
      });
      const appState = await invoke<AppPersistentState>("get_app_state");
      const nowTs = Date.now();
      const nextDeltaBps: Record<string, number> = {};
      const nextTrafficMap: Record<string, { total: number; ts: number }> = {};
      for (const sp of adminState.profiles) {
        const sk = getVpsProfileStableKey(sp);
        const total = (sp.total_up_bytes || 0) + (sp.total_down_bytes || 0);
        const prev = prevVpsTrafficRef.current[sk];
        if (prev && nowTs > prev.ts && nowTs - prev.ts <= 90_000 && total > prev.total) {
          const dtSec = Math.max(0.5, (nowTs - prev.ts) / 1000);
          nextDeltaBps[sk] = Math.round((total - prev.total) / dtSec);
        }
        nextTrafficMap[sk] = { total, ts: nowTs };
      }
      prevVpsTrafficRef.current = nextTrafficMap;
      setVpsRefreshDeltaBps(nextDeltaBps);

      setProfiles(appState.profiles);
      setVpsContainers(adminState.containers);
      setSyncedServerProfiles(adminState.profiles);
      setVpsMultiGroups(adminState.multi_groups || []);
      setVpsAntiSleepEnabled(Boolean(adminState.anti_sleep_enabled));
      setVpsUfwEnabled(Boolean(adminState.ufw_enabled));
      setVpsBlockRuEnabled(Boolean(adminState.block_ru_enabled));
      setVpsSshPasswordAuthEnabled(adminState.ssh_password_auth_enabled ?? true);
      setVpsSshAuthorizedKeys(adminState.ssh_authorized_keys || []);
      setVpsQemuAgentActive(adminState.qemu_agent_active ?? null);
      setVpsSshRecentLogins(adminState.ssh_recent_logins || []);
      setVpsSshSecurityWarnings(adminState.ssh_security_warnings || []);
      setVpsDetectedIpv4(adminState.detected_ipv4 || null);
      setVpsDetectedIpv6(adminState.detected_ipv6 || null);
      if (adminState.detected_ipv6 && !newKeyIpv6Host.trim()) {
        setNewKeyIpv6Host(adminState.detected_ipv6);
      }
      if (adminState.containers.length > 0) {
        const nextCid =
          selectedAdminContainerId && adminState.containers.some((c) => c.id === selectedAdminContainerId)
            ? selectedAdminContainerId
            : adminState.containers[0].id;
        setSelectedAdminContainerId(nextCid);
        const activeCont = adminState.containers.find((c) => c.id === nextCid);
        if (activeCont) {
          const avail = VPS_DEVICE_PROTOCOLS.filter((p) =>
            isProtocolAvailableInContainer(p, activeCont)
          );
          if (avail.length > 0 && !selectedAdminContainerId) {
            setSelectedDeviceProtocols(avail);
          }
        }
      } else {
        setSelectedAdminContainerId("");
      }
      if (appState.profiles.length > 0 && !selectedProfileId) {
        setSelectedProfileId(appState.profiles[0].id);
      }
      const transitioningToAdmin = !isVpsAdmin;
      if (transitioningToAdmin && !isMobilePlatform && popupMode === "vps_admin") {
        await invoke("set_vps_admin_window_mode", {
          authenticated: true,
          visible: false,
        }).catch(() => {});
      }
      setIsVpsAdmin(true);
      if (transitioningToAdmin && !isMobilePlatform && popupMode === "vps_admin") {
        await new Promise<void>((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
        );
        await invoke("set_vps_admin_window_mode", {
          authenticated: true,
          visible: true,
        }).catch(() => {});
      }
      if (!silent) {
        showNotice(
          "success",
          `Авторизация успешна! Контейнеров: ${adminState.containers.length}, ключей: ${adminState.profiles.length}`
        );
      }
    } catch (err: any) {
      if (!silent) {
        showNotice("error", `Ошибка авторизации на VPS: ${String(err)}`);
      }
    } finally {
      vpsAdminRefreshInFlightRef.current = false;
      setAdminLoginLoading(false);
    }
  };

  useEffect(() => {
    vpsCredsRef.current = vpsCreds;
  }, [vpsCreds]);

  useEffect(() => {
    syncedServerProfilesRef.current = syncedServerProfiles;
  }, [syncedServerProfiles]);

  useEffect(() => {
    if (
      !isVpsAdmin ||
      !vpsLiveMonitor ||
      (vpsAdminView !== "container_keys" && vpsAdminView !== "containers")
    ) {
      setVpsLiveTicking(false);
      void invoke("stop_vps_live_traffic_cmd").catch(() => {});
      return;
    }

    let cancelled = false;
    let timerId: number | null = null;
    let errorStreak = 0;
    const BASE_INTERVAL_MS = 12_000;
    const MAX_INTERVAL_MS = 60_000;

    const scheduleNext = (delayMs: number) => {
      if (cancelled) return;
      if (timerId !== null) window.clearTimeout(timerId);
      timerId = window.setTimeout(() => {
        void runLivePoll();
      }, delayMs);
    };

    const runLivePoll = async () => {
      if (cancelled) return;
      if (document.hidden) {
        scheduleNext(BASE_INTERVAL_MS);
        return;
      }
      if (vpsLivePollInFlightRef.current || vpsAdminRefreshInFlightRef.current) {
        scheduleNext(BASE_INTERVAL_MS);
        return;
      }
      const activeCreds = vpsCredsRef.current;
      const currentProfiles = syncedServerProfilesRef.current;
      if (
        !activeCreds.host.trim() ||
        !hasVpsSshAuth(activeCreds) ||
        currentProfiles.length === 0
      ) {
        scheduleNext(BASE_INTERVAL_MS);
        return;
      }

      vpsLivePollInFlightRef.current = true;
      setVpsLiveTicking(true);
      let nextDelay = BASE_INTERVAL_MS;
      try {
        const targets: VpsLiveProfileTarget[] = currentProfiles.map((p) => ({
          key: getVpsProfileStableKey(p),
          protocol: p.protocol,
          port: p.port,
          awg_local_address: p.awg_local_address || null,
        }));
        const stats = await invoke<VpsLiveProfileStat[]>("poll_vps_live_traffic_cmd", {
          creds: activeCreds,
          targets,
        });
        if (cancelled) return;

        errorStreak = 0;
        const statByKey = new Map<string, VpsLiveProfileStat>();
        const nowTs = Date.now();
        const nextDeltaBps: Record<string, number> = {};
        const nextTrafficMap: Record<string, { total: number; ts: number }> = {
          ...prevVpsTrafficRef.current,
        };

        for (const st of stats) {
          statByKey.set(st.key, st);
          const total = (st.total_up_bytes || 0) + (st.total_down_bytes || 0);
          const prev = prevVpsTrafficRef.current[st.key];
          if (prev && nowTs > prev.ts && nowTs - prev.ts <= 90_000 && total > prev.total) {
            const dtSec = Math.max(0.5, (nowTs - prev.ts) / 1000);
            nextDeltaBps[st.key] = Math.round((total - prev.total) / dtSec);
          }
          nextTrafficMap[st.key] = { total, ts: nowTs };
        }

        prevVpsTrafficRef.current = nextTrafficMap;
        setVpsRefreshDeltaBps(nextDeltaBps);
        setSyncedServerProfiles((prev) =>
          prev.map((p) => {
            const st = statByKey.get(getVpsProfileStableKey(p));
            if (!st) return p;
            return {
              ...p,
              total_up_bytes: st.total_up_bytes,
              total_down_bytes: st.total_down_bytes,
              vps_is_active: st.vps_is_active,
              vps_data_flowing: st.vps_data_flowing,
              vps_active_bps: st.vps_active_bps,
              vps_last_handshake_secs: st.vps_last_handshake_secs ?? null,
              vps_active_conns: st.vps_active_conns,
            };
          })
        );
      } catch {
        // Exponential backoff on errors to avoid triggering server rate limits / fail2ban
        errorStreak = Math.min(errorStreak + 1, 4);
        nextDelay = Math.min(MAX_INTERVAL_MS, BASE_INTERVAL_MS * Math.pow(2, errorStreak));
      } finally {
        vpsLivePollInFlightRef.current = false;
        if (!cancelled) {
          setVpsLiveTicking(false);
          scheduleNext(nextDelay);
        }
      }
    };

    const onVisibilityChange = () => {
      if (!document.hidden && !cancelled && !vpsLivePollInFlightRef.current) {
        scheduleNext(800);
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);

    void runLivePoll();

    return () => {
      cancelled = true;
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (timerId !== null) window.clearTimeout(timerId);
      void invoke("stop_vps_live_traffic_cmd").catch(() => {});
    };
  }, [isVpsAdmin, vpsLiveMonitor, vpsAdminView]);

  const handleLogoutVpsAdmin = async () => {
    const shouldTransitionWindow = !isMobilePlatform && popupMode === "vps_admin" && isVpsAdmin;
    if (shouldTransitionWindow) {
      await invoke("set_vps_admin_window_mode", {
        authenticated: false,
        visible: false,
      }).catch(() => {});
    }
    setIsVpsAdmin(false);
    setVpsLiveMonitor(false);
    void invoke("stop_vps_live_traffic_cmd").catch(() => {});
    setVpsLiveTicking(false);
    prevVpsTrafficRef.current = {};
    setVpsRefreshDeltaBps({});
    setVpsContainers([]);
    setSyncedServerProfiles([]);
    setVpsMultiGroups([]);
    setVpsDetectedIpv4(null);
    setVpsDetectedIpv6(null);
    setShowReplaceIpPanel(false);
    setShowSshKeysPanel(false);
    setShowVpsConsolePanel(false);
    setVpsConsoleEntries([]);
    setVpsConsoleInput("");
    setVpsConsoleCwd("~");
    setVpsConsoleHistoryIdx(-1);
    setReplaceIpResult(null);
    setVpsAntiSleepEnabled(false);
    setVpsUfwEnabled(false);
    setVpsBlockRuEnabled(false);
    setVpsFilterStatus(null);
    setVpsFilterCheckResult(null);
    setVpsFilterCheckInput("");
    setVpsSshPasswordAuthEnabled(true);
    setVpsSshAuthorizedKeys([]);
    setVpsQemuAgentActive(null);
    setVpsSshRecentLogins([]);
    setVpsSshSecurityWarnings([]);
    setExpandedMultiGroupIds([]);
    setSelectedAdminContainerId("");
    setVpsAdminView("containers");
    setConfirmDeleteContainerId(null);
    setLastCreatedKeys(null);
    setVpsCreds((prev) => ({
      ...prev,
      password: "",
      ssh_private_key: "",
      has_saved_ssh_key: false,
      ssh_key_passphrase: "",
    }));
    setGeneratedSshKey(null);
    setSshKeyGenPassphrase("");
    if (shouldTransitionWindow) {
      await new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      );
      await invoke("set_vps_admin_window_mode", {
        authenticated: false,
        visible: true,
      }).catch(() => {});
    }
    showNotice("info", "Вы вышли из режима управления VPS");
  };

  const handleReplaceVpsIp = async () => {
    const oldHost = replaceOldIp.trim();
    const newHost = replaceNewIp.trim();
    if (!oldHost || !newHost) {
      showNotice("error", "Укажите старый и новый IP-адрес (или домен) сервера.");
      return;
    }
    setReplaceIpBusy(true);
    setReplaceIpResult(null);
    try {
      const res = await invoke<ReplaceVpsIpResult>("replace_vps_ip_cmd", {
        oldHost,
        newHost,
      });
      setReplaceIpResult(res);
      const appState = await invoke<AppPersistentState>("get_app_state");
      setProfiles(appState.profiles);
      const cleanOld = oldHost.replace(/^\[|\]$/g, "").toLowerCase();
      const cleanNew = newHost.replace(/^\[|\]$/g, "");
      const currentVpsHost = (vpsCreds.host || "").trim().replace(/^\[|\]$/g, "").toLowerCase();
      const updatedCreds: VpsCredentials =
        currentVpsHost === cleanOld
          ? { ...vpsCreds, host: cleanNew }
          : vpsCreds;
      if (currentVpsHost === cleanOld) {
        setVpsCreds(updatedCreds);
      }
      setSyncedServerProfiles((prev) =>
        prev.map((p) => {
          const srv = (p.server || "").trim().replace(/^\[|\]$/g, "").toLowerCase();
          if (srv !== cleanOld) return p;
          const fresh = appState.profiles.find((ap) => ap.id === p.id);
          return fresh ? { ...p, server: fresh.server, uri: fresh.uri } : { ...p, server: cleanNew };
        })
      );
      showNotice("success", res.message);
    } catch (err: any) {
      showNotice("error", `Ошибка замены IP: ${String(err)}`);
    } finally {
      setReplaceIpBusy(false);
    }
  };

  const handleToggleVpsAntiSleep = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const nextEnable = !vpsAntiSleepEnabled;
    setVpsAntiSleepBusy(true);
    try {
      const result = await invoke<boolean>("toggle_vps_antisleep_cmd", {
        creds: vpsCreds,
        enable: nextEnable,
      });
      setVpsAntiSleepEnabled(result);
      showNotice(
        result ? "success" : "info",
        result
          ? "Фоновый анти-слип на VPS включён (keepalive 35с + защита от swap)"
          : "Фоновый анти-слип на VPS отключён"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsAntiSleepBusy(false);
    }
  };

  const handleToggleVpsUfw = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const nextEnable = !vpsUfwEnabled;
    setVpsUfwBusy(true);
    try {
      const result = await invoke<boolean>("toggle_vps_ufw_cmd", {
        creds: vpsCreds,
        enable: nextEnable,
      });
      setVpsUfwEnabled(result);
      showNotice(
        result ? "success" : "info",
        result
          ? "Фаервол UFW включён: открыты только SSH и активные порты VPN"
          : "Фаервол UFW на VPS отключён"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsUfwBusy(false);
    }
  };

  const handleToggleVpsQemuAgent = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const shouldDisable = vpsQemuAgentActive !== false;
    setVpsQemuAgentBusy(true);
    try {
      const active = await invoke<boolean>("toggle_vps_qemu_agent_cmd", {
        creds: vpsCreds,
        disable: shouldDisable,
      });
      setVpsQemuAgentActive(active);
      setVpsSshSecurityWarnings((prev) =>
        active
          ? prev.some((w) => w.includes("qemu-guest-agent"))
            ? prev
            : [
                "qemu-guest-agent активен — панель хостера может выполнять команды и добавлять SSH-ключи внутрь VPS.",
                ...prev,
              ]
          : prev.filter((w) => !w.includes("qemu-guest-agent"))
      );
      showNotice(
        shouldDisable ? "success" : "info",
        shouldDisable
          ? "qemu-guest-agent остановлен и замаскирован (guest-exec заблокирован)"
          : "qemu-guest-agent включён"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsQemuAgentBusy(false);
    }
  };

  const handleResetVpsHostKey = async () => {
    if (!vpsCreds.host.trim()) return;
    try {
      await invoke<boolean>("reset_vps_host_key_cmd", {
        host: vpsCreds.host.trim(),
        port: vpsCreds.ssh_port || 22,
      });
      setToast(null);
      showNotice("info", "Отпечаток SSH-сервера сброшен — повторите вход для сохранения нового ключа.");
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const syncFilterDraftFromStatus = (st: VpsTrafficFilterStatus) => {
    setVpsFilterStatus(st);
    setVpsFilterDraft(st.config);
    setVpsBlockRuEnabled(Boolean(st.config.enabled));
    setVpsFilterAllowDomainsText((st.config.allow_domains || []).join("\n"));
    setVpsFilterAllowIpsText((st.config.allow_ips || []).join("\n"));
    setVpsFilterBlockDomainsText((st.config.custom_block_domains || []).join("\n"));
    setVpsFilterBlockIpsText((st.config.custom_block_ips || []).join("\n"));
  };

  const handleLoadVpsTrafficFilter = async (silent = false) => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      if (!silent) showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    setVpsFilterLoading(true);
    try {
      const st = await invoke<VpsTrafficFilterStatus>("get_vps_traffic_filter_cmd", {
        creds: vpsCreds,
      });
      syncFilterDraftFromStatus(st);
      if (!silent) {
        showNotice("info", st.summary || "Статус фильтра обновлён");
      }
    } catch (err: any) {
      if (!silent) showNotice("error", String(err));
    } finally {
      setVpsFilterLoading(false);
    }
  };

  const handleOpenVpsTrafficFilter = () => {
    if (vpsAdminView === "traffic_filter") {
      setVpsAdminView("containers");
      return;
    }
    setVpsAdminView("traffic_filter");
    void handleLoadVpsTrafficFilter(true);
  };

  const handleApplyVpsTrafficFilter = async (
    options?: { forceZoneUpdate?: boolean; overrideEnabled?: boolean }
  ) => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const forceZone = Boolean(options?.forceZoneUpdate);
    const nextConfig: VpsTrafficFilterConfig = {
      enabled:
        options?.overrideEnabled !== undefined ? options.overrideEnabled : vpsFilterDraft.enabled,
      enable_kernel_ipset: vpsFilterDraft.enable_kernel_ipset,
      enable_geoip: vpsFilterDraft.enable_geoip,
      enable_domains: vpsFilterDraft.enable_domains,
      allow_domains: parseRoutingListText(vpsFilterAllowDomainsText),
      allow_ips: parseRoutingListText(vpsFilterAllowIpsText),
      custom_block_domains: parseRoutingListText(vpsFilterBlockDomainsText),
      custom_block_ips: parseRoutingListText(vpsFilterBlockIpsText),
    };
    if (forceZone) setVpsFilterUpdatingZones(true);
    else setVpsFilterApplying(true);
    try {
      const st = await invoke<VpsTrafficFilterStatus>("apply_vps_traffic_filter_cmd", {
        creds: vpsCreds,
        config: nextConfig,
        forceZoneUpdate: forceZone,
      });
      syncFilterDraftFromStatus(st);
      setVpsFilterCheckResult(null);
      showNotice(
        st.config.enabled ? "success" : "info",
        forceZone
          ? `Базы IP и правила фильтра обновлены (${st.ipset_v4_entries} IPv4 / ${st.ipset_v6_entries} IPv6, исключений: ${st.ipset_allow_v4_entries + st.ipset_allow_v6_entries})`
          : st.config.enabled
          ? st.summary || "Правила фильтра трафика применены на VPS"
          : "Фильтр исходящего трафика отключён на VPS"
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsFilterApplying(false);
      setVpsFilterUpdatingZones(false);
    }
  };

  const handleCheckVpsTrafficFilterTarget = async () => {
    const target = vpsFilterCheckInput.trim();
    if (!target) {
      showNotice("error", "Введите домен или IP для проверки");
      return;
    }
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Нет активных SSH-данных сервера");
      return;
    }
    setVpsFilterCheckBusy(true);
    try {
      const res = await invoke<VpsTrafficFilterCheckResult>(
        "check_vps_traffic_filter_target_cmd",
        {
          creds: vpsCreds,
          target,
        }
      );
      setVpsFilterCheckResult(res);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsFilterCheckBusy(false);
    }
  };

  const handleGenerateSshKey = async (options?: {
    applyToCreds?: boolean;
    switchAuthMode?: boolean;
    enableDeployInstall?: boolean;
  }) => {
    setVpsSshKeysBusy(true);
    try {
      const pair = await invoke<GeneratedSshKeyPair>("generate_ssh_keypair_cmd", {
        comment: sshKeyComment.trim() || "neuroveil-vpn",
        passphrase: sshKeyGenPassphrase.trim() || null,
      });
      setGeneratedSshKey(pair);
      if (options?.applyToCreds) {
        setVpsCreds((prev) => ({
          ...prev,
          ssh_private_key: pair.private_key,
          ssh_key_passphrase: sshKeyGenPassphrase.trim(),
          ssh_auth_mode: options.switchAuthMode ? "key" : prev.ssh_auth_mode,
          setup_ssh_key_on_deploy: options.enableDeployInstall
            ? true
            : prev.setup_ssh_key_on_deploy,
        }));
      }
      showNotice(
        "success",
        `Создан новый SSH-ключ ${pair.key_type} (${pair.fingerprint.slice(0, 22)}…). Обязательно скачайте приватный ключ!`
      );
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsSshKeysBusy(false);
    }
  };

  const handleImportSshKeyFile = async (
    file: File | null,
    options?: { applyToCreds?: boolean; switchAuthMode?: boolean }
  ) => {
    if (!file) return;
    try {
      const text = (await file.text()).trim();
      if (!text) {
        showNotice("error", "Выбранный файл пуст.");
        return;
      }
      if (
        text.startsWith("ssh-") ||
        text.startsWith("ecdsa-sha2-") ||
        text.startsWith("sk-ssh-") ||
        text.startsWith("sk-ecdsa-")
      ) {
        setCustomSshPubKeyInput(text.split(/\r?\n/)[0].trim());
        showNotice("info", "Публичный SSH-ключ (.pub) загружен. Нажмите «Добавить публичный ключ на VPS».");
        return;
      }
      if (options?.applyToCreds) {
        setVpsCreds((prev) => ({
          ...prev,
          ssh_private_key: text,
          ssh_auth_mode: options.switchAuthMode ? "key" : prev.ssh_auth_mode,
        }));
      }
      try {
        const info = await invoke<GeneratedSshKeyPair>("inspect_ssh_private_key_cmd", {
          privateKey: text,
          passphrase:
            (options?.applyToCreds
              ? vpsCreds.ssh_key_passphrase
              : sshKeyGenPassphrase
            )?.trim() || null,
        });
        setGeneratedSshKey(info);
        showNotice(
          "success",
          `Загружен приватный ключ ${info.key_type} (${info.fingerprint.slice(0, 22)}…)`
        );
      } catch (inspectErr: any) {
        // Key may be encrypted and require passphrase input
        setGeneratedSshKey({
          private_key: text,
          public_key: "",
          fingerprint: "",
          key_type: "Encrypted",
          comment: file.name,
          encrypted: true,
        });
        showNotice("info", String(inspectErr));
      }
    } catch (err: any) {
      showNotice("error", `Не удалось прочитать файл ключа: ${String(err)}`);
    }
  };

  const handleInstallSshKeyToVps = async (mode: "generated" | "custom_pub") => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const disablePass = mode === "generated" && sshDisablePassOnInstall;
    if (mode === "generated" && !generatedSshKey?.private_key?.trim()) {
      showNotice("error", "Сначала создайте или загрузите приватный SSH-ключ");
      return;
    }
    if (mode === "custom_pub" && !customSshPubKeyInput.trim()) {
      showNotice("error", "Вставьте публичный ключ (строка ssh-ed25519 ... или ssh-rsa ...)");
      return;
    }

    setVpsSshKeysBusy(true);
    try {
      const verifyPriv = mode === "generated" ? generatedSshKey!.private_key : null;
      const verifyPass =
        mode === "generated"
          ? sshKeyGenPassphrase.trim() || vpsCreds.ssh_key_passphrase?.trim() || null
          : null;
      const msg = await invoke<string>("install_vps_ssh_key_cmd", {
        creds: vpsCreds,
        publicKey: mode === "custom_pub" ? customSshPubKeyInput.trim() : null,
        verifyPrivateKey: verifyPriv,
        verifyPassphrase: verifyPass,
        disablePasswordAuth: disablePass,
      });

      let nextCreds = vpsCreds;
      if (mode === "generated" && verifyPriv) {
        nextCreds = {
          ...vpsCreds,
          ssh_private_key: verifyPriv,
          ssh_key_passphrase: verifyPass || "",
          ssh_auth_mode: disablePass ? "key" : vpsCreds.ssh_auth_mode || "password",
        };
        setVpsCreds(nextCreds);
      } else if (mode === "custom_pub") {
        setCustomSshPubKeyInput("");
      }
      if (disablePass) {
        setVpsSshPasswordAuthEnabled(false);
      }
      showNotice("success", msg);
      await handleLoginVpsAdmin(true, nextCreds);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsSshKeysBusy(false);
    }
  };

  const handleToggleVpsSshPasswordAuth = async () => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const nextAllow = !vpsSshPasswordAuthEnabled;
    if (!nextAllow && vpsSshAuthorizedKeys.length === 0) {
      showNotice(
        "error",
        "Сначала добавьте хотя бы один SSH-ключ на VPS, иначе после отключения пароля вы потеряете доступ."
      );
      return;
    }
    setVpsSshKeysBusy(true);
    try {
      const result = await invoke<boolean>("toggle_vps_ssh_password_auth_cmd", {
        creds: vpsCreds,
        allowPassword: nextAllow,
      });
      setVpsSshPasswordAuthEnabled(result);
      let nextCreds = vpsCreds;
      if (!result && (vpsCreds.ssh_private_key || "").trim()) {
        nextCreds = { ...vpsCreds, ssh_auth_mode: "key" };
        setVpsCreds(nextCreds);
      }
      showNotice(
        result ? "info" : "success",
        result
          ? "Вход по SSH-паролю на VPS снова включён"
          : "Вход по паролю отключён — VPS теперь защищён и принимает только SSH-ключи"
      );
      await handleLoginVpsAdmin(true, nextCreds);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsSshKeysBusy(false);
    }
  };

  const handleRemoveVpsSshKey = async (publicKey: string) => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    setVpsSshKeysBusy(true);
    try {
      const msg = await invoke<string>("remove_vps_ssh_key_cmd", {
        creds: vpsCreds,
        publicKey,
      });
      showNotice("info", msg);
      await handleLoginVpsAdmin(true);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setVpsSshKeysBusy(false);
    }
  };

  const handleManageContainer = async (
    containerId: string,
    action: "start" | "stop" | "restart" | "delete"
  ) => {
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    setContainerBusyId(containerId);
    try {
      const msg = await invoke<string>("manage_vps_container_cmd", {
        creds: vpsCreds,
        containerId,
        action,
      });
      setConfirmDeleteContainerId(null);
      if (action === "delete" && selectedAdminContainerId === containerId) {
        setVpsAdminView("containers");
      }
      showNotice("success", msg);
      await handleLoginVpsAdmin(true);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setContainerBusyId(null);
    }
  };

  const handleRunVpsConsoleCmd = async (cmdOverride?: string) => {
    const rawCmd = (cmdOverride ?? vpsConsoleInput).trim();
    if (!rawCmd || vpsConsoleBusy) return;
    if (!vpsCreds.host.trim() || !hasVpsSshAuth(vpsCreds)) {
      showNotice("error", "Введите IP-адрес сервера и пароль или SSH-ключ");
      return;
    }
    const usedCwd = vpsConsoleCwd;
    const nowTime = new Date().toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
    if (cmdOverride === undefined) {
      setVpsConsoleInput("");
    }
    setVpsConsoleHistory((prev) =>
      prev[prev.length - 1] === rawCmd ? prev : [...prev.slice(-49), rawCmd]
    );
    setVpsConsoleHistoryIdx(-1);
    setVpsConsoleBusy(true);
    try {
      const res = await invoke<VpsConsoleExecResult>("exec_vps_console_cmd", {
        creds: vpsCreds,
        command: rawCmd,
        cwd: usedCwd && usedCwd !== "~" ? usedCwd : null,
      });
      if (res.cwd) {
        setVpsConsoleCwd(res.cwd);
      }
      setVpsConsoleEntries((prev) => [
        ...prev.slice(-79),
        {
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          command: rawCmd,
          cwd: usedCwd,
          stdout: res.stdout,
          exitCode: res.exit_code,
          time: nowTime,
        },
      ]);
    } catch (err: any) {
      setVpsConsoleEntries((prev) => [
        ...prev.slice(-79),
        {
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          command: rawCmd,
          cwd: usedCwd,
          stdout: "",
          exitCode: 1,
          error: String(err),
          time: nowTime,
        },
      ]);
    } finally {
      setVpsConsoleBusy(false);
      setTimeout(() => {
        const container = vpsConsoleEndRef.current?.parentElement;
        if (container) {
          container.scrollTop = container.scrollHeight;
        }
      }, 40);
    }
  };

  const handleOpenVpsSystemTerminal = async () => {
    if (!vpsCreds.host.trim()) {
      showNotice("error", "Укажите IP-адрес сервера");
      return;
    }
    try {
      const msg = await invoke<string>("open_vps_system_terminal_cmd", {
        creds: vpsCreds,
      });
      showNotice("info", msg);
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const toggleDeviceProtocol = (protoKey: VpsDeviceProtocolId) => {
    setSelectedDeviceProtocols((prev) =>
      prev.includes(protoKey) ? prev.filter((p) => p !== protoKey) : [...prev, protoKey]
    );
  };

  const selectContainerAvailableProtocols = (containerId?: string) => {
    const targetId = containerId ?? selectedAdminContainerId;
    const cont = vpsContainers.find((c) => c.id === targetId);
    if (!cont) return;
    const avail = VPS_DEVICE_PROTOCOLS.filter((p) => isProtocolAvailableInContainer(p, cont));
    setSelectedDeviceProtocols(avail);
  };

  const handleCreateDeviceKey = async () => {
    if (!deviceNameInput.trim()) {
      showNotice("error", "Введите название устройства или имя друга");
      return;
    }
    if (selectedDeviceProtocols.length === 0) {
      showNotice("error", "Выберите хотя бы один протокол для выпуска ключа");
      return;
    }
    if (!vpsCreds.host.trim()) {
      showNotice(
        "error",
        "Не указан IP-адрес VPS сервера. Выпуск ключей доступен только владельцу VPS."
      );
      return;
    }
    if (!hasVpsSshAuth(vpsCreds)) {
      showNotice(
        "error",
        "Для выпуска ключа на сервере требуется пароль или SSH-ключ. Доступ разрешен только владельцу сервера."
      );
      return;
    }
    setCreatingDevice(true);
    try {
      const effectiveCreds: VpsCredentials = {
        ...vpsCreds,
        use_ipv6: newKeyUseIpv6,
        ipv6_host: newKeyUseIpv6
          ? (newKeyIpv6Host.trim() || vpsDetectedIpv6 || vpsCreds.ipv6_host || "")
          : "",
      };
      const res = await invoke<{ created: VpnProfile[]; skipped: string[] }>("create_device_keys", {
        creds: effectiveCreds,
        deviceName: deviceNameInput.trim(),
        protocols: selectedDeviceProtocols,
        containerId: selectedAdminContainerId || null,
      });
      setLastCreatedKeys(res);
      if (res.created.length > 0) {
        setDeviceNameInput("");
        await handleLoginVpsAdmin(true);
        if (res.created.length === 1 && res.skipped.length === 0) {
          showNotice("success", `Ключ для <${res.created[0].name}> успешно создан на VPS!`);
          await handleOpenQrModal(res.created[0]);
        } else {
          const skipSuffix =
            res.skipped.length > 0
              ? ` Пропущено (${res.skipped.length}): ${res.skipped[0]}`
              : "";
          showNotice(
            res.skipped.length > 0 ? "info" : "success",
            `Создано ключей: ${res.created.length}.${skipSuffix}`
          );
        }
      } else {
        showNotice(
          "error",
          res.skipped.length > 0
            ? res.skipped.join(" ")
            : "Не удалось создать ни одного ключа для выбранных протоколов"
        );
      }
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setCreatingDevice(false);
    }
  };

  const buildCurrentRoutingObject = (
    override?: Partial<RoutingConfig>
  ): RoutingConfig => ({
    ...routing,
    direct_domains: parseRoutingListText(directDomainsText),
    proxy_domains: parseRoutingListText(proxyDomainsText),
    direct_ips: parseRoutingListText(directIpsText),
    proxy_ips: parseRoutingListText(proxyIpsText),
    direct_processes: directProcessesList,
    proxy_processes: proxyProcessesList,
    ...override,
  });

  const [routingAutoSaveState, setRoutingAutoSaveState] = useState<"idle" | "saving" | "saved">("idle");
  const routingSavedBadgeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const syncAndApplyRoutingImmediately = async (
    nextRouting: RoutingConfig,
    deferVpnReload = false
  ) => {
    const targetPid = routingProfileId || selectedProfileId || profiles[0]?.id;
    setRouting(nextRouting);
    setRoutingAutoSaveState("saving");
    setProfiles((prev) => prev.map((p) => (p.routing ? { ...p, routing: undefined } : p)));
    const isTunnelActive = Boolean(status.connected || status.is_connecting);
    if (isTunnelActive && deferVpnReload) {
      deferredMobileRoutingReloadRef.current = true;
    } else if (!deferVpnReload) {
      deferredMobileRoutingReloadRef.current = false;
    }
    try {
      if (!deferVpnReload) {
        // Always delegate to Rust `apply_routing_on_the_fly` so it checks the live
        // tunnel state (`is_vpn_running`) and immediately hot-reloads WinpkFilter/sing-box
        // even when triggered from a popup window whose local `status.connected` may lag.
        const newStatus = await invoke<VpnStatus>("apply_routing_on_the_fly", {
          routing: nextRouting,
          profileId: targetPid || null,
          presetId: activePresetId || null,
        });
        applyStatusUpdate(newStatus);
      } else {
        await invoke<RoutingConfig>("save_routing_config", {
          routing: nextRouting,
          profileId: targetPid || null,
        });
      }
      setRoutingAutoSaveState("saved");
      if (routingSavedBadgeTimerRef.current) {
        clearTimeout(routingSavedBadgeTimerRef.current);
      }
      routingSavedBadgeTimerRef.current = setTimeout(() => {
        setRoutingAutoSaveState("idle");
      }, 2200);
    } catch (err) {
      console.error("Auto-apply routing error:", err);
      setRoutingAutoSaveState("idle");
    }
  };

  const syncRoutingRef = useRef(syncAndApplyRoutingImmediately);
  syncRoutingRef.current = syncAndApplyRoutingImmediately;
  const buildCurrentRoutingObjectRef = useRef(buildCurrentRoutingObject);
  buildCurrentRoutingObjectRef.current = buildCurrentRoutingObject;

  const addProcessItem = (
    target: "proxy" | "direct",
    value: string,
    deferVpnReload = false
  ) => {
    const trimmed = value.trim();
    if (!trimmed) return;
    const curProxy = proxyProcessesListRef.current;
    const curDirect = directProcessesListRef.current;
    const nextProxy =
      target === "proxy"
        ? curProxy.includes(trimmed)
          ? curProxy
          : [...curProxy, trimmed]
        : curProxy.filter((x) => x !== trimmed);
    const nextDirect =
      target === "direct"
        ? curDirect.includes(trimmed)
          ? curDirect
          : [...curDirect, trimmed]
        : curDirect.filter((x) => x !== trimmed);

    proxyProcessesListRef.current = nextProxy;
    directProcessesListRef.current = nextDirect;
    setProxyProcessesList(nextProxy);
    setDirectProcessesList(nextDirect);
    // Inside preset editor popup (or mobile processes picker opened FROM routing_rules), keep changes as draft until Save
    const parentMobileMode =
      mobilePopupStackRef.current.length >= 2
        ? mobilePopupStackRef.current[mobilePopupStackRef.current.length - 2]?.mode
        : null;
    if (
      popupParamsRef.current.mode === "routing_rules" ||
      (isMobilePlatformRef.current &&
        popupParamsRef.current.mode === "processes" &&
        parentMobileMode === "routing_rules")
    ) {
      return;
    }
    const nextRouting = buildCurrentRoutingObject({
      proxy_processes: nextProxy,
      direct_processes: nextDirect,
    });
    const shouldDeferReload =
      deferVpnReload || (isMobilePlatformRef.current && popupParamsRef.current.mode === "processes");
    void syncAndApplyRoutingImmediately(nextRouting, shouldDeferReload);
  };

  const addProcessItemRef = useRef(addProcessItem);
  addProcessItemRef.current = addProcessItem;

  const removeProcessItem = (
    target: "proxy" | "direct",
    value: string,
    deferVpnReload = false
  ) => {
    const curProxy = proxyProcessesListRef.current;
    const curDirect = directProcessesListRef.current;
    const nextProxy =
      target === "proxy"
        ? curProxy.filter((x) => x !== value)
        : curProxy;
    const nextDirect =
      target === "direct"
        ? curDirect.filter((x) => x !== value)
        : curDirect;

    proxyProcessesListRef.current = nextProxy;
    directProcessesListRef.current = nextDirect;
    setProxyProcessesList(nextProxy);
    setDirectProcessesList(nextDirect);
    const parentMobileMode =
      mobilePopupStackRef.current.length >= 2
        ? mobilePopupStackRef.current[mobilePopupStackRef.current.length - 2]?.mode
        : null;
    if (
      popupParamsRef.current.mode === "routing_rules" ||
      (isMobilePlatformRef.current &&
        popupParamsRef.current.mode === "processes" &&
        parentMobileMode === "routing_rules")
    ) {
      return;
    }
    const nextRouting = buildCurrentRoutingObject({
      proxy_processes: nextProxy,
      direct_processes: nextDirect,
    });
    const shouldDeferReload =
      deferVpnReload || (isMobilePlatformRef.current && popupParamsRef.current.mode === "processes");
    void syncAndApplyRoutingImmediately(nextRouting, shouldDeferReload);
  };

  const handleAddInstalledRuApps = async () => {
    try {
      const installed = await invoke<RunningProcessInfo[]>("get_running_processes");
      const knownSet = new Set(POPULAR_RU_ANDROID_PACKAGES);
      const matched = installed
        .map((p) => p.path.trim())
        .filter((pkg) => knownSet.has(pkg));
      const curDirect = directProcessesListRef.current;
      const curProxy = proxyProcessesListRef.current;
      const toAdd = matched.filter((pkg) => !curDirect.includes(pkg));
      if (toAdd.length === 0) {
        showNotice(
          "info",
          matched.length > 0
            ? `Все найденные РУ-приложения (${matched.length} шт.) уже в списке мимо VPN`
            : "Популярные РУ-приложения среди установленных не найдены — выберите их вручную через «+ Выбрать приложение»"
        );
        return;
      }
      const nextDirect = [...curDirect, ...toAdd];
      const nextProxy = curProxy.filter((x) => !toAdd.includes(x));
      directProcessesListRef.current = nextDirect;
      proxyProcessesListRef.current = nextProxy;
      setDirectProcessesList(nextDirect);
      setProxyProcessesList(nextProxy);
      if (popupParamsRef.current.mode !== "routing_rules") {
        const nextRouting = buildCurrentRoutingObject({
          proxy_processes: nextProxy,
          direct_processes: nextDirect,
        });
        await syncAndApplyRoutingImmediately(nextRouting);
      }
      showNotice("success", `Добавлено РУ-приложений мимо VPN: ${toAdd.length} шт.`);
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handlePickExeFile = async (target: "proxy" | "direct") => {
    try {
      const path = await invoke<string | null>("pick_exe_file");
      if (path) {
        addProcessItem(target, path);
        showNotice("info", `Добавлен файл: ${path.split("\\").pop()}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handlePickFolder = async (target: "proxy" | "direct") => {
    try {
      const folder = await invoke<string | null>("pick_folder");
      if (folder) {
        addProcessItem(target, folder);
        showNotice("info", `Добавлена папка: ${folder}`);
      }
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const loadRunningProcesses = async () => {
    setProcSearch("");
    setLoadingProcs(true);
    try {
      const list = await invoke<RunningProcessInfo[]>("get_running_processes");
      setRunningProcs(list);
    } catch (err: any) {
      showNotice("error", String(err));
    } finally {
      setLoadingProcs(false);
    }
  };

  const handleOpenProcessModal = async (target: "proxy" | "direct") => {
    try {
      await openPopupWindow(
        "processes",
        routingProfileId || popupParamsRef.current.profileId || selectedProfileId || null,
        target
      );
    } catch (err: any) {
      showNotice("error", String(err));
    }
  };

  const handleSelectPreset = async (preset: RoutingPreset) => {
    if (isApplyingPreset) return;
    const prevSnapshot = {
      activePresetId,
      routing,
      proxyProcessesList,
      directProcessesList,
      proxyDomainsText,
      directDomainsText,
      proxyIpsText,
      directIpsText,
    };
    setActivePresetId(preset.id);
    setProxyProcessesList(preset.proxy_processes);
    setDirectProcessesList(preset.direct_processes);
    const nextProxyDomains = Array.isArray(preset.proxy_domains)
      ? preset.proxy_domains
      : parseRoutingListText(proxyDomainsText);
    const nextDirectDomains = Array.isArray(preset.direct_domains)
      ? preset.direct_domains
      : parseRoutingListText(directDomainsText);
    const nextProxyIps = Array.isArray(preset.proxy_ips)
      ? preset.proxy_ips
      : parseRoutingListText(proxyIpsText);
    const nextDirectIps = Array.isArray(preset.direct_ips)
      ? preset.direct_ips
      : parseRoutingListText(directIpsText);
    if (Array.isArray(preset.proxy_domains)) setProxyDomainsText(nextProxyDomains.join("\n"));
    if (Array.isArray(preset.direct_domains)) setDirectDomainsText(nextDirectDomains.join("\n"));
    if (Array.isArray(preset.proxy_ips)) setProxyIpsText(nextProxyIps.join("\n"));
    if (Array.isArray(preset.direct_ips)) setDirectIpsText(nextDirectIps.join("\n"));

    const updatedRouting = buildCurrentRoutingObject({
      default_outbound: preset.default_outbound,
      proxy_processes: preset.proxy_processes,
      direct_processes: preset.direct_processes,
      proxy_domains: nextProxyDomains,
      direct_domains: nextDirectDomains,
      proxy_ips: nextProxyIps,
      direct_ips: nextDirectIps,
      split_tunneling: true,
    });
    setRouting(updatedRouting);

    const targetPid = routingProfileId || selectedProfileId || profiles[0]?.id;
    setProfiles((prev) => prev.map((p) => (p.routing ? { ...p, routing: undefined } : p)));
    setIsApplyingPreset(true);
    try {
      const newStatus = await invoke<VpnStatus>("apply_routing_preset", {
        presetId: preset.id,
        profileId: targetPid || null,
      });
      applyStatusUpdate(newStatus);
      showNotice(
        newStatus.connected || newStatus.is_connecting ? "success" : "info",
        newStatus.connected || newStatus.is_connecting
          ? `⚡ Предустановка «${preset.name}» мгновенно применена на лету!`
          : `Предустановка «${preset.name}» выбрана`
      );
    } catch (err: any) {
      setActivePresetId(prevSnapshot.activePresetId);
      setRouting(prevSnapshot.routing);
      setProxyProcessesList(prevSnapshot.proxyProcessesList);
      setDirectProcessesList(prevSnapshot.directProcessesList);
      setProxyDomainsText(prevSnapshot.proxyDomainsText);
      setDirectDomainsText(prevSnapshot.directDomainsText);
      setProxyIpsText(prevSnapshot.proxyIpsText);
      setDirectIpsText(prevSnapshot.directIpsText);
      showNotice("error", `Ошибка применения предустановки: ${String(err)}`);
    } finally {
      setIsApplyingPreset(false);
    }
  };

  const handleSavePresetFromRulesModal = async (
    targetList: "proxy" | "direct",
    editPresetId: string | null
  ) => {
    if (savingPresetDraftRef.current) return;
    const trimmed = presetDraftName.trim();
    if (!trimmed) {
      setPresetNameError(true);
      showNotice("error", "Введите название предустановки");
      setTimeout(() => presetNameInputRef.current?.focus(), 20);
      return;
    }

    setPresetNameError(false);
    savingPresetDraftRef.current = true;
    setSavingPresetDraft(true);

    // targetList === "proxy" means "Только выбранное через VPN" (default_outbound = "direct")
    // targetList === "direct" means "Весь трафик через VPN кроме исключений" (default_outbound = "proxy")
    const effectiveOutbound: "direct" | "proxy" = targetList === "proxy" ? "direct" : "proxy";
    const curProxyDomains = parseRoutingListText(proxyDomainsText);
    const curDirectDomains = parseRoutingListText(directDomainsText);
    const curProxyIps = parseRoutingListText(proxyIpsText);
    const curDirectIps = parseRoutingListText(directIpsText);

    const existingPreset = editPresetId
      ? routingPresets.find((p) => p.id === editPresetId)
      : null;

    const savedPreset: RoutingPreset = {
      id: existingPreset ? existingPreset.id : `custom-preset-${Date.now()}`,
      name: trimmed,
      description: `Пользовательский набор (${proxyProcessesList.length} прог. VPN, ${directProcessesList.length} прог. мимо, ${curProxyDomains.length + curDirectDomains.length} доменов, ${curProxyIps.length + curDirectIps.length} IP)`,
      default_outbound: effectiveOutbound,
      proxy_processes: [...proxyProcessesList],
      direct_processes: [...directProcessesList],
      proxy_domains: curProxyDomains,
      direct_domains: curDirectDomains,
      proxy_ips: curProxyIps,
      direct_ips: curDirectIps,
      is_builtin: false,
    };

    try {
      const updatedList = await invoke<RoutingPreset[]>("save_routing_preset", {
        preset: savedPreset,
      });
      setRoutingPresets(updatedList);
      setActivePresetId(savedPreset.id);

      const targetPid = routingProfileId || selectedProfileId || profiles[0]?.id;
      const updatedRouting = buildCurrentRoutingObject({
        split_tunneling: true,
        default_outbound: savedPreset.default_outbound,
        proxy_processes: savedPreset.proxy_processes,
        direct_processes: savedPreset.direct_processes,
        proxy_domains: curProxyDomains,
        direct_domains: curDirectDomains,
        proxy_ips: curProxyIps,
        direct_ips: curDirectIps,
      });
      setRouting(updatedRouting);
      setProfiles((prev) => prev.map((p) => (p.routing ? { ...p, routing: undefined } : p)));

      const newStatus = await invoke<VpnStatus>("apply_routing_preset", {
        presetId: savedPreset.id,
        profileId: targetPid || null,
      });
      applyStatusUpdate(newStatus);
      showNotice(
        newStatus.connected || newStatus.is_connecting ? "success" : "info",
        newStatus.connected || newStatus.is_connecting
          ? `⚡ Предустановка «${savedPreset.name}» сохранена и применена на лету!`
          : `Предустановка «${savedPreset.name}» сохранена`
      );
      await closePopupWindow(true);
    } catch (err: any) {
      showNotice("error", `Ошибка сохранения предустановки: ${String(err)}`);
    } finally {
      savingPresetDraftRef.current = false;
      setSavingPresetDraft(false);
    }
  };

  const handleDeletePreset = async (presetId: string) => {
    try {
      const updatedList = await invoke<RoutingPreset[]>("delete_routing_preset", {
        presetId,
      });
      setRoutingPresets(updatedList);
      if (activePresetId === presetId) {
        setActivePresetId(null);
      }
      showNotice("info", "Предустановка удалена");
    } catch (err: any) {
      showNotice("error", `Ошибка удаления: ${String(err)}`);
    }
  };

  const handleCopyPresetUri = async (preset: RoutingPreset) => {
    try {
      const uri = await invoke<string>("export_routing_preset_uri", {
        presetId: preset.id,
      });
      await navigator.clipboard.writeText(uri);
      showNotice("success", `Ссылка nvpreset:// для «${preset.name}» скопирована!`);
    } catch (err: any) {
      showNotice("error", `Ошибка копирования пресета: ${String(err)}`);
    }
  };

  const handleExportPresetFile = async (preset: RoutingPreset) => {
    try {
      const savedPath = await invoke<string | null>("export_routing_preset_file", {
        presetId: preset.id,
      });
      if (savedPath) {
        showNotice("success", `Пресет «${preset.name}» сохранён в файл`);
      }
    } catch (err: any) {
      showNotice("error", `Ошибка экспорта пресета: ${String(err)}`);
    }
  };

  const handleImportPresetFile = async () => {
    try {
      const res = await invoke<{
        preset: RoutingPreset;
        presets: RoutingPreset[];
        merged: boolean;
        deduped_removed: number;
      } | null>("import_routing_preset_file");
      if (!res) return;
      setRoutingPresets(res.presets);
      const dedupSuffix =
        res.deduped_removed > 0 ? `, удалено дублей: ${res.deduped_removed}` : "";
      showNotice(
        "success",
        res.merged
          ? `Пресет «${res.preset.name}» объединён с существующим${dedupSuffix}`
          : `Пресет «${res.preset.name}» импортирован${dedupSuffix}`
      );
    } catch (err: any) {
      showNotice("error", `Ошибка импорта пресета: ${String(err)}`);
    }
  };

  const handleImportPresetFromClipboard = async () => {
    try {
      const clip = (await navigator.clipboard.readText()).trim();
      if (!clip) {
        showNotice("error", "Буфер обмена пуст. Скопируйте ссылку nvpreset:// или JSON пресета.");
        return;
      }
      const res = await invoke<{
        preset: RoutingPreset;
        presets: RoutingPreset[];
        merged: boolean;
        deduped_removed: number;
      }>("import_routing_preset_text", { rawText: clip });
      setRoutingPresets(res.presets);
      const dedupSuffix =
        res.deduped_removed > 0 ? `, удалено дублей: ${res.deduped_removed}` : "";
      showNotice(
        "success",
        res.merged
          ? `Пресет «${res.preset.name}» объединён из буфера${dedupSuffix}`
          : `Пресет «${res.preset.name}» импортирован из буфера${dedupSuffix}`
      );
    } catch (err: any) {
      showNotice("error", `Не удалось импортировать пресет из буфера: ${String(err)}`);
    }
  };

  const renderProtocolBadge = (protocol: string, version?: string | null) => (
    <ProtocolBadge protocol={protocol} version={version} lightTheme={isLightTheme} />
  );

  const allPopupModes = [
    "key",
    "vps",
    "vps_admin",
    "logs",
    "qr",
    "edit",
    "routing_rules",
    "processes",
    "confirm_clean",
    "speedtest",
    "premium_buy",
  ];

  const renderPopupScreen = (overlayMode: boolean) => {
    const isPopupMaximizable =
      popupMode === "vps" ||
      (popupMode === "vps_admin" && isVpsAdmin) ||
      popupMode === "logs" ||
      popupMode === "edit" ||
      popupMode === "routing_rules" ||
      popupMode === "processes" ||
      popupMode === "speedtest";
    const [rawPopupRulesTarget, rawPopupEditPresetId] = (popupParams.submode || "proxy").split("|");
    const popupRulesTarget: "proxy" | "direct" =
      rawPopupRulesTarget === "direct" ? "direct" : "proxy";
    const popupEditPresetId = rawPopupEditPresetId?.trim() || null;
    const popupProcTarget = popupParams.submode === "direct" ? "direct" : "proxy";

    const popupHeaderTitle =
      popupMode === "key"
        ? "Вставить ключ или создать туннель"
        : popupMode === "vps"
        ? "Добавить VPS — Автодеплой по SSH"
        : popupMode === "vps_admin"
        ? isVpsAdmin
          ? "Управление VPS — Контейнеры и ключи"
          : "Авторизация на VPS-сервере"
        : popupMode === "logs"
        ? isMobilePlatform
          ? "Журнал ядра libbox"
          : "Журнал ядра sing-box"
        : popupMode === "qr"
        ? `QR-код: ${qrModalProfile?.name || "Подключение"}`
        : popupMode === "edit"
        ? `Редактирование: ${editingProfile?.name || "Конфигурация"}`
        : popupMode === "routing_rules"
        ? popupEditPresetId
          ? "Редактирование предустановки маршрутизации"
          : "Новая предустановка маршрутизации"
        : popupMode === "processes"
        ? isMobilePlatform
          ? "Выбор приложения Android"
          : "Выбор из запущенных процессов"
        : popupMode === "speedtest"
        ? "Тест соединения — Скорость, Пинг и Диагностика"
        : popupMode === "premium_buy"
        ? "Оформление подписки Premium"
        : "Подтвердите очистку сервера";

    return (
      <div
        data-theme={currentTheme.id}
        data-theme-mode={isLightTheme ? "light" : "dark"}
        data-window-inactive={!isMobilePlatform && !windowFocused ? "true" : undefined}
        style={{
          ...cssVarsStyle,
          borderColor: overlayMode ? undefined : "var(--color-accent-border)",
        }}
        className={
          overlayMode
            ? `fixed inset-0 z-50 flex flex-col h-screen w-screen overflow-hidden mobile-safe-bottom ${
                isLightTheme ? "text-slate-900" : "text-slate-100"
              } select-none bg-[#090d16]`
            : `nv-popup-window flex flex-col h-screen w-screen overflow-hidden ${
                isLightTheme ? "text-slate-900" : "text-slate-100"
              } select-none bg-[#090d16] border rounded-xl shadow-2xl relative`
        }
      >
        {/* Top Titlebar: Mobile Fullscreen Overlay Header or Desktop Floating Popup Header */}
        {overlayMode ? (
          <header
            style={{
              backgroundColor: "var(--bg-sidebar)",
              borderBottomColor: "var(--color-accent-border)",
            }}
            className="mobile-safe-top w-full flex items-center justify-between gap-2 px-3 pb-2.5 border-b shrink-0 select-none z-30"
          >
            <button
              type="button"
              onClick={() => void closePopupWindow()}
              className="w-8 h-8 rounded-xl bg-slate-800/80 hover:bg-slate-700 text-slate-200 flex items-center justify-center shrink-0 cursor-pointer transition"
              title="Назад"
            >
              <ChevronLeft className="w-4 h-4" />
            </button>
            <div className="flex items-center gap-2 min-w-0 flex-1 justify-center">
              <img
                src={appIconLogo}
                alt="NeuroVeil"
                className="w-4 h-4 rounded object-cover pointer-events-none shrink-0"
              />
              <span className="text-xs font-bold tracking-tight text-white truncate">
                {popupHeaderTitle}
              </span>
            </div>
            <button
              type="button"
              onClick={() => void closePopupWindow()}
              className="w-8 h-8 rounded-xl bg-slate-800/80 hover:bg-rose-600 text-slate-300 hover:text-white flex items-center justify-center shrink-0 cursor-pointer transition"
              title="Закрыть"
            >
              <X className="w-4 h-4" />
            </button>
          </header>
        ) : (
          <header className="h-9 w-full flex items-center justify-between px-3 pt-0.5 shrink-0 select-none cursor-default z-30 bg-transparent">
            <div
              className="flex-1 h-full flex items-center gap-2 min-w-0 cursor-default"
              onMouseDown={handleMouseDownDrag}
              onDoubleClick={isPopupMaximizable ? handleDoubleClickMaximize : undefined}
              data-tauri-drag-region
            >
              <img
                src={appIconLogo}
                alt="NeuroVeil"
                className="w-4 h-4 rounded object-cover pointer-events-none shrink-0"
              />
              <span className="text-xs font-bold tracking-tight text-white pointer-events-none truncate">
                {popupHeaderTitle}
              </span>
            </div>

            <div
              className="flex items-center space-x-1 shrink-0 -mr-1 z-40 relative"
              data-tauri-drag-region="false"
              onMouseDown={(e) => e.stopPropagation()}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                data-tauri-drag-region="false"
                onMouseDown={(e) => e.stopPropagation()}
                onClick={async (e) => {
                  e.stopPropagation();
                  try {
                    await invoke("app_minimize");
                  } catch {}
                }}
                className="w-7 h-6 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-white/10 transition cursor-pointer"
                title="Свернуть"
              >
                <Minus className="w-3.5 h-3.5 pointer-events-none" />
              </button>
              {isPopupMaximizable && (
                <button
                  type="button"
                  data-tauri-drag-region="false"
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={async (e) => {
                    e.stopPropagation();
                    try {
                      await invoke("app_toggle_maximize");
                    } catch {}
                  }}
                  className="w-7 h-6 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-white/10 transition cursor-pointer"
                  title="Развернуть"
                >
                  <Square className="w-3 h-3 pointer-events-none" />
                </button>
              )}
              <button
                type="button"
                data-tauri-drag-region="false"
                onMouseDown={(e) => e.stopPropagation()}
                onClick={async (e) => {
                  e.stopPropagation();
                  await closePopupWindow();
                }}
                className="w-7 h-6 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-rose-600 transition cursor-pointer"
                title="Закрыть окно"
              >
                <X className="w-3.5 h-3.5 pointer-events-none" />
              </button>
            </div>
          </header>
        )}

        {/* Toast Banner inside Popup Window */}
        {toast && (
          <div
            key={toastSeq}
            className={`toast-notice absolute bottom-3 left-2.5 right-2.5 z-[70] flex items-center justify-between gap-2 px-3 py-2.5 rounded-xl shadow-2xl border text-xs font-semibold backdrop-blur-md ${
              toastClosing ? "toast-exit" : "toast-enter"
            } ${
              toast.type === "success"
                ? "bg-emerald-700/95 border-emerald-400 text-white shadow-emerald-500/30"
                : toast.type === "error"
                ? "bg-rose-700/95 border-rose-400 text-white shadow-rose-500/30"
                : "bg-slate-900/95 border-cyan-400 text-cyan-100 shadow-cyan-500/30"
            }`}
          >
            <div className="flex items-center gap-2 min-w-0">
              {toast.type === "success" && <CheckCircle2 className="w-4 h-4 text-emerald-200 shrink-0" />}
              {toast.type === "error" && <XCircle className="w-4 h-4 text-rose-200 shrink-0" />}
              {toast.type === "info" && <Sparkles className="w-4 h-4 text-cyan-300 shrink-0" />}
              <span className="text-white font-medium break-words">{toast.text}</span>
              {toast.type === "error" && toast.text.includes("SSH_HOST_KEY_CHANGED") && (
                <button
                  type="button"
                  onClick={() => void handleResetVpsHostKey()}
                  className="ml-1 px-2 py-1 rounded-lg bg-white/20 hover:bg-white/30 text-[10.5px] font-bold text-white whitespace-nowrap shrink-0 cursor-pointer"
                >
                  Сбросить отпечаток
                </button>
              )}
            </div>
            <button
              type="button"
              onClick={dismissToast}
              className="text-white/70 hover:text-white transition p-0.5 shrink-0 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {/* Persistent New Update Notification Banner (mobile overlay only — desktop popups have no tabs) */}
        {overlayMode &&
          updateInfo?.has_update &&
          !installingUpdate &&
          dismissedUpdateBannerVer !== updateInfo.latest_version && (
            <div
              className={`mx-3.5 mt-1 mb-0.5 px-3 py-2 rounded-xl flex items-center justify-between gap-2 shrink-0 select-none ${
                isLightTheme
                  ? "bg-amber-500/15 text-amber-900"
                  : "bg-amber-500/12 text-amber-100"
              }`}
            >
              <button
                type="button"
                onClick={() => {
                  void closePopupWindow();
                  setActiveTab("about");
                }}
                className="flex items-center gap-2 min-w-0 text-left cursor-pointer group"
                title="Открыть описание обновления в разделе «О программе»"
              >
                <Sparkles
                  className={`w-4 h-4 shrink-0 ${
                    isLightTheme ? "text-amber-600" : "text-amber-400"
                  }`}
                />
                <div className="min-w-0">
                  <div className="text-[11.5px] font-bold leading-tight truncate group-hover:underline">
                    Доступно обновление v{updateInfo.latest_version}
                  </div>
                  <div
                    className={`text-[10px] truncate ${
                      isLightTheme ? "text-amber-800/80" : "text-amber-200/75"
                    }`}
                  >
                    Нажмите «Обновить» для установки новой версии
                  </div>
                </div>
              </button>

              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => void handleInstallUpdate()}
                  className="px-2.5 py-1 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-[11px] font-bold text-white transition flex items-center gap-1 cursor-pointer keep-white"
                >
                  <Download className="w-3 h-3 shrink-0" />
                  <span>Обновить</span>
                </button>
                <button
                  type="button"
                  onClick={() => setDismissedUpdateBannerVer(updateInfo.latest_version)}
                  className={`p-1 rounded-lg transition cursor-pointer ${
                    isLightTheme
                      ? "text-amber-800/70 hover:text-amber-950 hover:bg-amber-500/20"
                      : "text-amber-200/60 hover:text-white hover:bg-white/10"
                  }`}
                  title="Скрыть уведомление"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          )}

        {/* POPUP 2: ВСТАВИТЬ КЛЮЧ */}
        {popupMode === "key" && (
          <div className="flex-1 flex flex-col justify-between p-5 overflow-y-auto space-y-4">
            <div className="space-y-3.5">
              <div className="flex items-center gap-3">
                <div className="w-11 h-11 rounded-2xl bg-indigo-500/15 border border-indigo-500/40 flex items-center justify-center text-indigo-400 shrink-0 shadow-lg shadow-indigo-500/10">
                  <Key className="w-5 h-5" />
                </div>
                <div>
                  <h2 className="text-sm font-bold text-white">Вставить ключ или текст конфига</h2>
                  <p className="text-[11px] text-slate-400">
                    Поддерживаются ключи <code>veil://</code>, <code>obscure://</code>, <code>hydra://</code>, <code>vless://</code>, <code>awg://</code>, <code>hy2://</code> или текст <code>[Interface]</code>
                  </p>
                </div>
              </div>

              <div className="space-y-2">
                <textarea
                  rows={5}
                  placeholder="Вставьте сюда ссылку-ключ (veil://..., obscure://..., hydra://..., vless://..., awg://..., hy2://...) или полный текст .conf / .json"
                  value={uriInput}
                  onChange={(e) => {
                    setUriInput(e.target.value);
                    if (keyVerifyResult) setKeyVerifyResult(null);
                  }}
                  className="w-full p-3 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs font-mono text-cyan-200 focus:border-cyan-500 focus:outline-none select-text resize-none"
                />

                <div className="flex flex-wrap gap-2">
                  {isMobilePlatform && (
                    <button
                      type="button"
                      onClick={() => void handleScanQrCode()}
                      className="px-3 py-2 rounded-xl bg-cyan-600/20 hover:bg-cyan-600/35 border border-cyan-500/50 text-xs font-bold text-cyan-300 flex items-center gap-1.5 transition cursor-pointer"
                    >
                      <ScanLine className="w-3.5 h-3.5" />
                      <span>Сканировать QR</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        const clip = await navigator.clipboard.readText();
                        if (clip) {
                          const cleaned = clip.trim();
                          setUriInput(cleaned);
                          void handleVerifyKeyInput(cleaned);
                        }
                      } catch {}
                    }}
                    className="px-3 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
                  >
                    Вставить из буфера
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleVerifyKeyInput()}
                    disabled={keyVerifyBusy || !uriInput.trim()}
                    className="px-3 py-2 rounded-xl bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/40 disabled:opacity-50 text-xs font-semibold text-cyan-200 flex items-center gap-1.5 transition cursor-pointer"
                  >
                    {keyVerifyBusy ? (
                      <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <ShieldCheck className="w-3.5 h-3.5" />
                    )}
                    <span>{keyVerifyBusy ? "Проверка..." : "Проверить"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleImportUri()}
                    disabled={keyVerifyBusy || importingUri}
                    className="flex-1 py-2 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-60 text-xs font-bold text-white shadow-lg shadow-cyan-500/20 transition cursor-pointer keep-white"
                  >
                    {keyVerifyBusy
                      ? "Проверка ключа..."
                      : importingUri
                      ? "Импорт ключа..."
                      : "Импортировать ключ"}
                  </button>
                </div>

                {(keyVerifyBusy || keyVerifyResult) && (
                  <div
                    className={`p-3 rounded-xl border text-[11px] space-y-2 ${
                      keyVerifyBusy
                        ? "bg-slate-900/70 border-cyan-500/35 text-slate-200"
                        : !keyVerifyResult?.format_ok || !keyVerifyResult?.all_credentials_ok
                        ? "bg-rose-950/35 border-rose-500/40 text-rose-100"
                        : keyVerifyResult.all_reachable
                        ? "bg-emerald-950/30 border-emerald-500/40 text-emerald-100"
                        : "bg-amber-950/30 border-amber-500/40 text-amber-100"
                    }`}
                  >
                    {keyVerifyBusy ? (
                      <div className="flex items-center gap-2 text-cyan-300 font-semibold">
                        <RefreshCw className="w-3.5 h-3.5 animate-spin shrink-0" />
                        <span>Проверяем формат, параметры и доступность сервера...</span>
                      </div>
                    ) : keyVerifyResult && (
                      <>
                        <div className="flex flex-wrap items-center gap-2 font-semibold">
                          <span className={`inline-flex items-center gap-1 ${keyVerifyResult.format_ok ? "text-emerald-300" : "text-rose-300"}`}>
                            {keyVerifyResult.format_ok ? <CheckCircle2 className="w-3.5 h-3.5" /> : <XCircle className="w-3.5 h-3.5" />}
                            Формат
                          </span>
                          <span className="text-slate-600">→</span>
                          <span
                            className={`inline-flex items-center gap-1 ${
                              !keyVerifyResult.format_ok
                                ? "text-slate-500"
                                : keyVerifyResult.all_credentials_ok
                                ? "text-emerald-300"
                                : "text-rose-300"
                            }`}
                          >
                            {keyVerifyResult.format_ok && keyVerifyResult.all_credentials_ok ? (
                              <CheckCircle2 className="w-3.5 h-3.5" />
                            ) : (
                              <XCircle className="w-3.5 h-3.5" />
                            )}
                            Параметры
                          </span>
                          <span className="text-slate-600">→</span>
                          <span
                            className={`inline-flex items-center gap-1 ${
                              !keyVerifyResult.all_credentials_ok
                                ? "text-slate-500"
                                : keyVerifyResult.all_reachable
                                ? "text-emerald-300"
                                : keyVerifyResult.any_reachable
                                ? "text-amber-300"
                                : "text-rose-300"
                            }`}
                          >
                            {keyVerifyResult.all_credentials_ok && keyVerifyResult.all_reachable ? (
                              <CheckCircle2 className="w-3.5 h-3.5" />
                            ) : (
                              <AlertTriangle className="w-3.5 h-3.5" />
                            )}
                            Доступность
                          </span>
                        </div>

                        {keyVerifyResult.format_error && (
                          <div className="text-[11px] text-rose-200 leading-snug break-words">
                            {keyVerifyResult.format_error}
                          </div>
                        )}

                        {keyVerifyResult.items.length > 0 && (
                          <div className="space-y-1.5 max-h-36 overflow-y-auto pr-1 custom-scrollbar">
                            {keyVerifyResult.items.map((item, idx) => (
                              <div
                                key={`${item.protocol}-${item.server}-${item.port}-${idx}`}
                                className="px-2.5 py-1.5 rounded-lg bg-[#070b14]/80 border border-white/10 space-y-0.5"
                              >
                                <div className="flex items-center justify-between gap-2">
                                  <div className="flex items-center gap-1.5 min-w-0">
                                    <ProtocolBadge protocol={item.protocol} lightTheme={isLightTheme} />
                                    <span className="font-mono text-[10.5px] text-slate-200 truncate">
                                      {formatHostPort(item.server, item.port)}
                                    </span>
                                  </div>
                                  {!item.credentials_ok ? (
                                    <span className="text-[10px] font-bold text-rose-300 shrink-0">Ошибка</span>
                                  ) : item.reachable ? (
                                    <span className="text-[10px] font-mono font-bold text-emerald-300 shrink-0">
                                      {item.latency_ms ? `${item.latency_ms} мс` : "OK"}
                                      {item.route_used === "proxy" ? " · VPN" : ""}
                                    </span>
                                  ) : (
                                    <span className="text-[10px] font-bold text-amber-300 shrink-0">Нет ответа</span>
                                  )}
                                </div>
                                <div
                                  className={`text-[10px] leading-snug break-words ${
                                    !item.credentials_ok
                                      ? "text-rose-200"
                                      : item.reachable
                                      ? "text-slate-300"
                                      : "text-amber-200"
                                  }`}
                                >
                                  {item.message}
                                </div>
                              </div>
                            ))}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                )}
              </div>

              {/* Optional manual creation toggle inside Key popup */}
              <div className="pt-1">
                <button
                  type="button"
                  onClick={() => setShowNewProfileForm(!showNewProfileForm)}
                  className="text-xs font-semibold text-cyan-400 hover:text-cyan-300 flex items-center gap-1.5 transition cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5" />
                  <span>{showNewProfileForm ? "Скрыть ручной ввод параметров" : "Или ввести параметры сервера вручную"}</span>
                </button>

                {showNewProfileForm && (
                  <div className="mt-2.5 p-3 rounded-xl bg-[#111827] border border-cyan-500/40 space-y-2.5">
                    <div className="grid grid-cols-2 gap-2">
                      <div className="col-span-2 space-y-1.5">
                        <label className="block text-[10px] text-slate-400">Выберите протокол</label>
                        <div className="grid grid-cols-2 gap-1.5 max-h-44 overflow-y-auto pr-1 custom-scrollbar">
                          {(
                            [
                              "veil",
                              "obscure",
                              "enigma_v2",
                              "vless",
                              "amneziawg",
                              "awg_vless",
                              "wireguard",
                              "hysteria2",
                            ] as const
                          ).map((protoKey) => {
                            const meta = getProtocolMeta(protoKey);
                            const isSelected = newProfile.protocol === protoKey;
                            return (
                              <button
                                key={protoKey}
                                type="button"
                                onClick={() => {
                                  const isAwg31 =
                                    protoKey === "amneziawg" ||
                                    protoKey === "awg_vless";
                                  const isWg = protoKey === "wireguard";
                                  const isHydra = protoKey === "enigma_v2";
                                  const isVeil = protoKey === "veil";
                                  const isObscure = protoKey === "obscure";
                                  setNewProfile({
                                    ...newProfile,
                                    protocol: protoKey as any,
                                    sni: isHydra
                                      ? (newProfile.sni || "www.microsoft.com")
                                      : isVeil || isObscure
                                      ? (newProfile.sni || "www.cloudflare.com")
                                      : newProfile.sni,
                                    veil_padding: isVeil || isObscure ? true : newProfile.veil_padding,
                                    veil_auto_fallback: isVeil ? true : newProfile.veil_auto_fallback,
                                    obscure_mode: isObscure ? (newProfile.obscure_mode || "h2") : newProfile.obscure_mode,
                                    hydra_max_chunk_kb: isHydra ? (newProfile.hydra_max_chunk_kb || 11) : newProfile.hydra_max_chunk_kb,
                                    hydra_pool_size: isHydra ? (newProfile.hydra_pool_size || 6) : newProfile.hydra_pool_size,
                                    awg_local_address: isHydra
                                      ? (newProfile.awg_local_address || "10.8.8.2/24")
                                      : isWg
                                      ? (newProfile.awg_local_address || "10.8.2.2/32")
                                      : newProfile.awg_local_address,
                                    port:
                                      protoKey === "vless"
                                        ? 443
                                        : isVeil
                                        ? 2083
                                        : isObscure
                                        ? 2087
                                        : isHydra
                                        ? 2053
                                        : isWg
                                        ? 51820
                                        : isAwg31
                                        ? getRandomInt(21000, 55000)
                                        : 8443,
                                  });
                                }}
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
                                className="relative overflow-hidden p-2 rounded-xl border text-left transition cursor-pointer flex flex-col gap-1"
                              >
                                <span
                                  style={{
                                    background: meta.isHybrid ? meta.gradientLine : meta.accent,
                                  }}
                                  className="absolute left-0 top-0 bottom-0 w-1"
                                />
                                <div className="flex items-center justify-between gap-1 pl-1.5">
                                  <span className="text-[11px] font-bold text-white truncate flex items-center gap-1.5">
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
                                    className="text-[8.5px] px-1.5 py-0.5 rounded border font-mono font-bold shrink-0"
                                  >
                                    {meta.isHybrid ? "ГИБРИД" : meta.shortBadge.split("•")[0].trim()}
                                  </span>
                                </div>
                                <p className="protocol-card-desc text-[9.5px] leading-snug pl-1.5 line-clamp-2">
                                  {meta.description}
                                </p>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">Название</label>
                        <input
                          type="text"
                          placeholder="Мой туннель"
                          value={newProfile.name}
                          onChange={(e) => setNewProfile({ ...newProfile, name: e.target.value })}
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">IP / Сервер</label>
                        <input
                          type="text"
                          placeholder="185.x.x.x"
                          value={newProfile.server}
                          onChange={(e) => setNewProfile({ ...newProfile, server: e.target.value })}
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">Порт</label>
                        <input
                          type="number"
                          value={newProfile.port}
                          onChange={(e) => setNewProfile({ ...newProfile, port: Number(e.target.value) || 443 })}
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          SNI / Домен
                        </label>
                        <input
                          type="text"
                          value={newProfile.sni}
                          onChange={(e) => setNewProfile({ ...newProfile, sni: e.target.value })}
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white"
                        />
                      </div>
                      <div className="col-span-2">
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Пароль / UUID / Приватный ключ
                        </label>
                        <input
                          type="text"
                          placeholder="Пароль, UUID или Base64 PrivateKey"
                          value={newProfile.password}
                          onChange={(e) =>
                            setNewProfile({
                              ...newProfile,
                              password: e.target.value,
                              awg_private_key: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                        />
                      </div>
                    </div>
                    <div className="flex justify-end gap-2 pt-1">
                      <button
                        type="button"
                        onClick={handleSaveManualProfile}
                        className="px-3.5 py-1.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-xs font-bold text-white cursor-pointer"
                      >
                        Сохранить туннель
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {/* POPUP 3: ДОБАВИТЬ VPS (АВТОДЕПЛОЙ ПО SSH) */}
        {popupMode === "vps" && (
          <div className="flex-1 overflow-y-auto p-4 flex flex-col justify-between min-h-0 space-y-4">
            <div className="space-y-4">
              {/* Card 1: Server SSH Parameters */}
              <div className="p-4 rounded-2xl bg-[#111827] border border-slate-800/90 space-y-3.5">
                <div className="flex items-center justify-between">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-cyan-400 flex items-center gap-1.5">
                    <Server className="w-3.5 h-3.5 text-cyan-400" />
                    1. Параметры сервера VPS (SSH)
                  </h3>
                  <button
                    type="button"
                    onClick={handleTestMainServer}
                    disabled={mainCheckStatus.busy || vpsBusy !== "idle"}
                    className="px-2.5 py-1 rounded-lg bg-amber-500/20 hover:bg-amber-500/30 border border-amber-400/50 text-[11px] font-semibold text-amber-300 disabled:opacity-50 transition flex items-center gap-1.5 cursor-pointer"
                  >
                    <Wifi className="w-3 h-3 text-amber-400" />
                    {mainCheckStatus.busy ? "Проверка..." : "Проверить доступность"}
                  </button>
                </div>

                <div className="grid grid-cols-3 gap-3">
                  <div className="col-span-2">
                    <label className="block text-xs text-slate-400 mb-1">IP-адрес (IPv4 / IPv6) или домен VPS</label>
                    <input
                      type="text"
                      placeholder="185.22.14.99 или 2a01:4f8:c17:..."
                      value={vpsCreds.host}
                      onChange={(e) => setVpsCreds({ ...vpsCreds, host: e.target.value })}
                      className="w-full px-3 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-slate-400 mb-1">SSH Порт</label>
                    <input
                      type="number"
                      value={vpsCreds.ssh_port}
                      onChange={(e) =>
                        setVpsCreds({ ...vpsCreds, ssh_port: Number(e.target.value) || 22 })
                      }
                      className="w-full px-3 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                    />
                  </div>
                </div>

                {/* IPv6 Deployment Controls */}
                <div className="p-2.5 rounded-xl bg-cyan-950/20 border border-cyan-500/30 space-y-2">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <label className="flex items-center gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={Boolean(vpsCreds.use_ipv6)}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, use_ipv6: e.target.checked })}
                      />
                      <span className="text-[11px] font-bold text-cyan-300">
                        Создавать конфиги с IPv6 адресом сервера
                      </span>
                    </label>
                    <label className="flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={vpsCreds.enable_ipv6_tunnel ?? true}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, enable_ipv6_tunnel: e.target.checked })}
                      />
                      <span className="text-[10.5px] text-slate-300">
                        IPv6 внутри туннеля (NAT6)
                      </span>
                    </label>
                  </div>
                  {Boolean(vpsCreds.use_ipv6) && (
                    <div className="space-y-1">
                      <label className="block text-[10px] text-slate-400">
                        Публичный IPv6 сервера (опционально — если оставить пустым, определится автоматически на VPS)
                      </label>
                      <input
                        type="text"
                        placeholder="Например: 2a01:4f8:c17:1234::1 (или пусто для автоопределения)"
                        value={vpsCreds.ipv6_host || ""}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, ipv6_host: e.target.value })}
                        className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-[11px] text-white font-mono focus:border-cyan-500 focus:outline-none"
                      />
                    </div>
                  )}
                </div>

                {/* VPS Hardening & Network Controls */}
                <div className="p-2.5 rounded-xl bg-emerald-950/20 border border-emerald-500/30 space-y-2">
                  <div className="flex items-center gap-1.5 text-[11px] font-bold text-emerald-300">
                    <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                    <span>Защита VPS и анти-утечка RU</span>
                  </div>
                  <div className="space-y-1.5">
                    <label className="flex items-start gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        className="mt-0.5"
                        checked={vpsCreds.enable_ufw ?? true}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, enable_ufw: e.target.checked })}
                      />
                      <span className="text-[11px] text-slate-200 leading-snug">
                        <b className="text-emerald-300">Автоматический фаервол UFW</b> — закрывает все входящие порты, кроме SSH и выбранных портов VPN (с поддержкой Docker/NAT и IPv6).
                      </span>
                    </label>
                    <label className="flex items-start gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        className="mt-0.5"
                        checked={Boolean(vpsCreds.block_ru_on_vps)}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, block_ru_on_vps: e.target.checked })}
                      />
                      <span className="text-[11px] text-slate-200 leading-snug">
                        <b className="text-amber-300">Фильтр исходящего трафика на VPS</b> (<code className="text-[10px] text-slate-300">ipset/iptables + GeoIP + домены</code>) — серверная фильтрация на уровне ядра и контейнеров (с настройкой исключений в разделе «Фильтр трафика»).
                      </span>
                    </label>
                    <label className="flex items-start gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        className="mt-0.5"
                        checked={Boolean(vpsCreds.disable_qemu_agent)}
                        onChange={(e) => setVpsCreds({ ...vpsCreds, disable_qemu_agent: e.target.checked })}
                      />
                      <span className="text-[11px] text-slate-200 leading-snug">
                        <b className="text-rose-300">Отключить qemu-guest-agent</b> — защищает от подстановки SSH-ключей и выполнения команд через скомпрометированную панель хостера (сброс пароля из панели перестанет работать).
                      </span>
                    </label>
                    <label className="flex items-start gap-2 cursor-pointer">
                      <input
                        type="checkbox"
                        className="mt-0.5"
                        checked={Boolean(vpsCreds.setup_ssh_key_on_deploy)}
                        onChange={(e) =>
                          setVpsCreds({
                            ...vpsCreds,
                            setup_ssh_key_on_deploy: e.target.checked,
                            disable_ssh_password_auth: e.target.checked
                              ? Boolean(vpsCreds.disable_ssh_password_auth)
                              : false,
                          })
                        }
                      />
                      <span className="text-[11px] text-slate-200 leading-snug">
                        <b className="text-cyan-300">Настроить вход по SSH-ключу (Ed25519)</b> — установит публичный ключ на сервер и выполнит контрольную проверку входа по ключу.
                      </span>
                    </label>
                    {Boolean(vpsCreds.setup_ssh_key_on_deploy) && (
                      <div className="ml-5 p-2.5 rounded-xl bg-[#0b101d] border border-cyan-500/30 space-y-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() =>
                              void handleGenerateSshKey({
                                applyToCreds: true,
                                enableDeployInstall: true,
                              })
                            }
                            disabled={vpsSshKeysBusy}
                            className="px-2.5 py-1 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-500/40 text-[11px] font-semibold text-cyan-200 flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
                          >
                            <Key className="w-3 h-3" />
                            <span>Создать ключ Ed25519</span>
                          </button>
                          <label className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer">
                            <Upload className="w-3 h-3" />
                            <span>Загрузить файл</span>
                            <input
                              type="file"
                              className="hidden"
                              onChange={(e) => {
                                const f = e.target.files?.[0] || null;
                                e.target.value = "";
                                void handleImportSshKeyFile(f, { applyToCreds: true });
                              }}
                            />
                          </label>
                          {generatedSshKey && (
                            <>
                              <button
                                type="button"
                                onClick={() =>
                                  downloadTextFile("id_ed25519", generatedSshKey.private_key)
                                }
                                className="px-2.5 py-1 rounded-lg bg-emerald-500/20 hover:bg-emerald-500/30 border border-emerald-500/40 text-[11px] font-semibold text-emerald-200 flex items-center gap-1 cursor-pointer"
                              >
                                <Download className="w-3 h-3" />
                                <span>id_ed25519</span>
                              </button>
                              {generatedSshKey.public_key && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    downloadTextFile("id_ed25519.pub", `${generatedSshKey.public_key}\n`)
                                  }
                                  className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer"
                                >
                                  <Download className="w-3 h-3" />
                                  <span>.pub</span>
                                </button>
                              )}
                            </>
                          )}
                        </div>
                        {(vpsCreds.ssh_private_key || "").trim() || vpsCreds.has_saved_ssh_key ? (
                          <div className="text-[10.5px] text-emerald-300 flex items-center gap-1.5">
                            <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                            <span className="truncate">
                              {(vpsCreds.ssh_private_key || "").trim()
                                ? `Ключ готов к установке${generatedSshKey?.fingerprint ? ` (${generatedSshKey.fingerprint})` : ""} — обязательно сохраните приватный файл!`
                                : "Сохранённый SSH-ключ защищён Windows DPAPI и будет использован автоматически."}
                            </span>
                          </div>
                        ) : (
                          <div className="text-[10.5px] text-amber-300">
                            Нажмите «Создать ключ Ed25519» или загрузите существующий приватный ключ.
                          </div>
                        )}
                        <label className="flex items-start gap-2 cursor-pointer pt-0.5">
                          <input
                            type="checkbox"
                            className="mt-0.5"
                            checked={Boolean(vpsCreds.disable_ssh_password_auth)}
                            onChange={(e) =>
                              setVpsCreds({ ...vpsCreds, disable_ssh_password_auth: e.target.checked })
                            }
                          />
                          <span className="text-[10.5px] text-slate-300 leading-snug">
                            <b className="text-rose-300">Отключить вход по паролю после проверки ключа</b> (максимальная защита от брутфорса; клиент автоматически переключится на вход по ключу).
                          </span>
                        </label>
                      </div>
                    )}
                  </div>
                </div>

                {/* SSH Auth Mode Switcher */}
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs text-slate-400">Способ авторизации SSH</span>
                    <div className="inline-flex p-0.5 rounded-xl bg-[#0b101d] border border-slate-800">
                      <button
                        type="button"
                        onClick={() => setVpsCreds({ ...vpsCreds, ssh_auth_mode: "password" })}
                        className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition cursor-pointer ${
                          vpsCreds.ssh_auth_mode !== "key"
                            ? "bg-cyan-500/20 text-cyan-200 border border-cyan-500/40"
                            : "text-slate-400 hover:text-slate-200"
                        }`}
                      >
                        По паролю
                      </button>
                      <button
                        type="button"
                        onClick={() => setVpsCreds({ ...vpsCreds, ssh_auth_mode: "key" })}
                        className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition cursor-pointer flex items-center gap-1 ${
                          vpsCreds.ssh_auth_mode === "key"
                            ? "bg-cyan-500/20 text-cyan-200 border border-cyan-500/40"
                            : "text-slate-400 hover:text-slate-200"
                        }`}
                      >
                        <Key className="w-3 h-3" />
                        <span>По SSH-ключу</span>
                      </button>
                    </div>
                  </div>

                  {vpsCreds.ssh_auth_mode !== "key" ? (
                    <div className="grid grid-cols-2 gap-3">
                      <div>
                        <label className="block text-xs text-slate-400 mb-1">Логин SSH</label>
                        <input
                          type="text"
                          value={vpsCreds.username}
                          onChange={(e) => setVpsCreds({ ...vpsCreds, username: e.target.value })}
                          className="w-full px-3 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-xs text-slate-400 mb-1">Пароль root / SSH</label>
                        <div className="relative">
                          <input
                            type={showVpsPassword ? "text" : "password"}
                            placeholder="••••••••••••"
                            value={vpsCreds.password}
                            onChange={(e) => setVpsCreds({ ...vpsCreds, password: e.target.value })}
                            className="w-full pl-3 pr-8 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                          />
                          <button
                            type="button"
                            onClick={() => setShowVpsPassword(!showVpsPassword)}
                            className="absolute right-2.5 top-2 text-slate-400 hover:text-slate-200"
                          >
                            {showVpsPassword ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                          </button>
                        </div>
                      </div>
                    </div>
                  ) : (
                    <div className="space-y-2.5">
                      <div className="grid grid-cols-2 gap-3">
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Логин SSH</label>
                          <input
                            type="text"
                            value={vpsCreds.username}
                            onChange={(e) => setVpsCreds({ ...vpsCreds, username: e.target.value })}
                            className="w-full px-3 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Passphrase (если ключ зашифрован)</label>
                          <div className="relative">
                            <input
                              type={showSshPassphrase ? "text" : "password"}
                              placeholder="Опционально"
                              value={vpsCreds.ssh_key_passphrase || ""}
                              onChange={(e) =>
                                setVpsCreds({ ...vpsCreds, ssh_key_passphrase: e.target.value })
                              }
                              className="w-full pl-3 pr-8 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-cyan-500 focus:outline-none"
                            />
                            <button
                              type="button"
                              onClick={() => setShowSshPassphrase(!showSshPassphrase)}
                              className="absolute right-2.5 top-2 text-slate-400 hover:text-slate-200"
                            >
                              {showSshPassphrase ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                            </button>
                          </div>
                        </div>
                      </div>
                      <div className="space-y-1.5">
                        <div className="flex items-center justify-between gap-2 flex-wrap">
                          <label className="text-xs text-slate-400">Приватный SSH-ключ (OpenSSH / PEM)</label>
                          <div className="flex items-center gap-1.5">
                            <label className="px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[10.5px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer">
                              <Upload className="w-3 h-3" />
                              <span>Из файла</span>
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
                            <button
                              type="button"
                              onClick={() =>
                                void handleGenerateSshKey({
                                  applyToCreds: true,
                                  switchAuthMode: true,
                                })
                              }
                              disabled={vpsSshKeysBusy}
                              className="px-2 py-1 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-500/40 text-[10.5px] font-semibold text-cyan-200 flex items-center gap-1 cursor-pointer"
                            >
                              <Key className="w-3 h-3" />
                              <span>Создать Ed25519</span>
                            </button>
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
                          className="w-full p-2.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-[11px] font-mono text-cyan-200 focus:border-cyan-500 focus:outline-none select-text resize-none"
                        />
                      </div>
                    </div>
                  )}
                </div>

                {/* SSH Connection Mode: Direct vs Active VPN Tunnel */}
                <div className="space-y-1.5">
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
                          className="p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 flex items-center justify-between gap-3 cursor-pointer hover:border-cyan-500/40 transition select-none"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-2 flex-wrap">
                              <span className="text-[11.5px] font-semibold text-white">
                                Подключение SSH через активный VPN-туннель
                              </span>
                              {status.connected && (
                                <span className="text-[9.5px] px-1.5 py-0.5 rounded-full bg-emerald-500/16 text-emerald-300 font-semibold whitespace-nowrap">
                                  VPN активен
                                </span>
                              )}
                            </div>
                            <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                              {useAutoVpn
                                ? "Развёртывание и проверка SSH пойдут сразу через активный VPN-туннель."
                                : "Прямое SSH-подключение (при сбое всё равно сработает резерв через активный VPN)."}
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
                            className="w-full px-3 py-1.5 rounded-xl bg-[#0b101d] border border-slate-700/80 text-[11px] font-mono text-slate-200 placeholder-slate-500 focus:border-cyan-500 focus:outline-none select-text"
                          />
                        )}
                      </>
                    );
                  })()}
                </div>

                {mainCheckStatus.result && (
                  <div className="flex items-center gap-2 p-2 rounded-xl bg-emerald-950/40 border border-emerald-500/30 text-emerald-300 text-[11px]">
                    <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                    <span className="truncate"><b>VPS доступен:</b> {mainCheckStatus.result}</span>
                  </div>
                )}
                {mainCheckStatus.error && (
                  <div className="flex items-center gap-2 p-2 rounded-xl bg-rose-950/40 border border-rose-500/30 text-rose-300 text-[11px]">
                    <XCircle className="w-3.5 h-3.5 text-rose-400 shrink-0" />
                    <span className="truncate"><b>VPS недоступен:</b> {mainCheckStatus.error}</span>
                  </div>
                )}

                <div className="flex flex-wrap gap-2 pt-1">
                  <button
                    onClick={handleTestSsh}
                    disabled={vpsBusy !== "idle"}
                    className="px-3.5 py-2 rounded-xl bg-gradient-to-r from-amber-500 to-yellow-600 hover:from-amber-400 hover:to-yellow-500 disabled:opacity-50 text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white"
                  >
                    <Wifi className="w-3.5 h-3.5" />
                    {vpsBusy === "testing" ? "Проверка..." : "Проверить SSH"}
                  </button>

                  <button
                    onClick={handleDeployVps}
                    disabled={vpsBusy !== "idle"}
                    className="flex-1 py-2 px-4 rounded-xl bg-gradient-to-r from-emerald-600 to-teal-600 hover:from-emerald-500 hover:to-teal-500 disabled:opacity-50 text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white"
                  >
                    <Zap className="w-3.5 h-3.5" />
                    {vpsBusy === "deploying" ? "Развертывание на VPS..." : "Развернуть VPN на сервере"}
                  </button>

                  <button
                    onClick={() =>
                      void openPopupWindow("confirm_clean", null, vpsCreds.host.trim() || "VPS")
                    }
                    disabled={vpsBusy !== "idle"}
                    className="px-3 py-2 rounded-xl bg-rose-950/50 hover:bg-rose-900/60 border border-rose-500/30 disabled:opacity-50 text-xs font-semibold text-rose-300 flex items-center justify-center gap-1.5 cursor-pointer"
                    title="Очистить сервер"
                  >
                    <Trash2 className="w-3.5 h-3.5 text-rose-400" />
                    <span>Очистить</span>
                  </button>
                </div>
              </div>

              {/* Card 2: Protocol Selection */}
              <div className="p-4 rounded-2xl bg-[#111827] border border-slate-800/90 space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-xs font-bold uppercase tracking-wider text-indigo-400 flex items-center gap-1.5">
                    <Layers className="w-3.5 h-3.5 text-indigo-400" />
                    2. Протоколы для автоматической установки
                  </h3>
                  <span className="text-[10px] text-slate-400">
                    Гибриды отмечены градиентом
                  </span>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {(
                    [
                      { key: "veil", field: "deploy_veil", defaultChecked: true },
                      { key: "obscure", field: "deploy_obscure", defaultChecked: true },
                      { key: "enigma_v2", field: "deploy_hydra", defaultChecked: true },
                      { key: "vless", field: "deploy_vless", defaultChecked: true },
                      { key: "amneziawg", field: "deploy_awg", defaultChecked: true },
                      { key: "awg_vless", field: "deploy_awg_vless", defaultChecked: true },
                      { key: "wireguard", field: "deploy_wg", defaultChecked: false },
                      { key: "hysteria2", field: "deploy_hy2", defaultChecked: true },
                    ] as const
                  ).map((item) => {
                    const meta = getProtocolMeta(item.key);
                    const checked = Boolean((vpsCreds as any)[item.field] ?? item.defaultChecked);
                    return (
                      <label
                        key={item.key}
                        style={{
                          background: "var(--bg-card-alt, #0b101d)",
                          borderColor: checked
                            ? "var(--color-accent-border, rgba(100, 116, 139, 0.65))"
                            : "var(--border-card, rgba(51, 65, 85, 0.55))",
                        }}
                        className="relative overflow-hidden flex items-start gap-2.5 p-2.5 pl-3.5 rounded-xl border cursor-pointer transition hover:border-slate-600"
                      >
                        <span
                          style={{
                            background: meta.isHybrid ? meta.gradientLine : meta.accent,
                          }}
                          className="absolute left-0 top-0 bottom-0 w-1"
                        />
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setVpsCreds({ ...vpsCreds, [item.field]: e.target.checked } as VpsCredentials)
                          }
                          className="mt-0.5 shrink-0"
                        />
                        <div className="min-w-0 flex-1 space-y-1">
                          <div className="flex items-center justify-between gap-1.5">
                            <span className="text-xs font-bold text-white flex items-center gap-1.5 truncate">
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
                          <p className="protocol-card-desc text-[10.5px] leading-snug">
                            {meta.description}
                          </p>
                        </div>
                      </label>
                    );
                  })}
                </div>
                {(vpsCreds.deploy_veil ?? true) && (
                  <div className="p-2.5 rounded-xl bg-emerald-950/20 border border-emerald-500/35 space-y-2.5">
                    <div>
                      <div className="text-[11px] font-bold text-emerald-300">
                        Параметры Veil Hybrid (QUIC/H3 BBR + авто-фоллбэк TLS 1.3 HTTP/2)
                      </div>
                      <div className="text-[10px] text-slate-400 leading-snug">
                        На VPS автоматически развернётся демон <code>neuroveil-veil-srv</code> (UDP+TCP, единый порт): QUIC/HTTP3 с RFC 9221 UDP Datagram + мгновенный фоллбэк в TLS/H2, Anti-TLS-in-TLS паддинг и HTTPS-фасад при активном сканировании.
                      </div>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Порт Veil (UDP + TCP)
                        </label>
                        <input
                          type="number"
                          value={vpsCreds.veil_port ? vpsCreds.veil_port : ""}
                          placeholder="2083"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              veil_port: e.target.value ? Number(e.target.value) || 0 : 0,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-emerald-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          TLS SNI (маскировка)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.veil_sni ?? "www.microsoft.com"}
                          placeholder="www.microsoft.com"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              veil_sni: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-emerald-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Домен узла (Let's Encrypt, опц.)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.veil_domain ?? ""}
                          placeholder="vpn.example.com"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              veil_domain: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-emerald-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Веб-фасад (HTTPS, опц.)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.veil_facade_url ?? ""}
                          placeholder="https://example.com"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              veil_facade_url: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-emerald-500 focus:outline-none"
                        />
                      </div>
                    </div>
                    <label className="flex items-center gap-2 text-[11px] text-emerald-200 cursor-pointer pt-0.5">
                      <input
                        type="checkbox"
                        checked={Boolean(vpsCreds.veil_quic_obfs)}
                        onChange={(e) =>
                          setVpsCreds({
                            ...vpsCreds,
                            veil_quic_obfs: e.target.checked,
                          })
                        }
                      />
                      <span>Защита QUIC Initial (Salamander — дополнительное шифрование заголовков UDP)</span>
                    </label>
                    <div className="text-[10px] text-slate-500 leading-snug">
                      Если указан домен (A-запись → IP VPS, облако Cloudflare серое), на VPS будет выпущен сертификат Let's Encrypt с автопродлением, а клиент проверит его по WebPKI — продление не ломает ключи. Без домена используется самоподписанный сертификат с SHA-256 пиннингом. Фасад общий для Veil и Obscure.
                    </div>
                  </div>
                )}
                {(vpsCreds.deploy_obscure ?? true) && (
                  <div className="p-2.5 rounded-xl bg-purple-950/20 border border-purple-500/35 space-y-2.5">
                    <div>
                      <div className="text-[11px] font-bold text-purple-300">
                        Параметры Obscure Stealth (TLS 1.3 HTTP/2 / Split-HTTP &lt;10 КБ + Relay)
                      </div>
                      <div className="text-[10px] text-slate-400 leading-snug">
                        Работает поверх чистого TCP TLS 1.3 с HTTP/2 Multiplex или раздельными потоками Split-HTTP (POST &lt;10 КБ + GET) для стабильной работы в корпоративных и мобильных сетях.
                      </div>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Порт Obscure (TCP/TLS)
                        </label>
                        <input
                          type="number"
                          value={vpsCreds.obscure_port ? vpsCreds.obscure_port : ""}
                          placeholder="2087"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              obscure_port: e.target.value ? Number(e.target.value) || 0 : 0,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Режим транспорта
                        </label>
                        <select
                          value={vpsCreds.obscure_mode === "split" ? "split" : "h2"}
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              obscure_mode: e.target.value === "split" ? "split" : "h2",
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-purple-500 focus:outline-none"
                        >
                          <option value="h2">TLS 1.3 HTTP/2 Multiplex (быстрый)</option>
                          <option value="split">Split-HTTP (&lt;10 КБ / CDN)</option>
                        </select>
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          TLS SNI (маскировка)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.obscure_sni ?? "www.microsoft.com"}
                          placeholder="www.microsoft.com"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              obscure_sni: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          CDN / Relay URL (опционально)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.obscure_relay_url ?? ""}
                          placeholder="https://cdn.example.com (опц.)"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              obscure_relay_url: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                        />
                      </div>
                    </div>
                  </div>
                )}
                {(vpsCreds.deploy_hydra ?? true) && (
                  <div className="p-2.5 rounded-xl bg-cyan-950/20 border border-cyan-500/35 space-y-2.5">
                    <div>
                      <div className="text-[11px] font-bold text-cyan-300">
                        Параметры Enigma v2 Hydra (TLS 1.3 • Микро-потоки + Relay)
                      </div>
                      <div className="text-[10px] text-slate-400 leading-snug">
                        На VPS автоматически скомпилируется dual-stack шлюз <code>neuroveil-hydra-srv</code> (IPv4+IPv6) и создастся книга <code>hydra.nvkey</code> (16 384 Б). Короткие микро-потоки (&lt;13 КБ) повышают стабильность на нестабильных каналах.
                      </div>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Порт Hydra (TCP/TLS)
                        </label>
                        <input
                          type="number"
                          value={vpsCreds.hydra_port ?? 2053}
                          placeholder="2053"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              hydra_port: e.target.value ? Number(e.target.value) || 2053 : 2053,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          TLS SNI (маскировка)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.hydra_sni ?? "www.microsoft.com"}
                          placeholder="www.microsoft.com"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              hydra_sni: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                      <div>
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          CDN / Relay URL (опционально)
                        </label>
                        <input
                          type="text"
                          value={vpsCreds.hydra_relay_url ?? ""}
                          placeholder="https://worker.example.com (опц.)"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              hydra_relay_url: e.target.value,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                    </div>
                  </div>
                )}
                {Boolean(vpsCreds.deploy_wg) && (
                  <div className="p-2.5 rounded-xl bg-rose-950/20 border border-rose-500/30 grid grid-cols-1 sm:grid-cols-2 gap-2.5 items-center">
                    <div>
                      <div className="text-[11px] font-bold text-rose-300">
                        Параметры WireGuard (Чистый WG)
                      </div>
                      <div className="text-[10px] text-slate-400 leading-snug">
                        Стандартный WireGuard без обфускации AWG (MTU 1420, PersistentKeepalive 25) — совместим с Keenetic, роутерами и официальным клиентом WireGuard.
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <div className="flex-1">
                        <label className="block text-[10px] text-slate-400 mb-0.5">
                          Порт WireGuard (UDP)
                        </label>
                        <input
                          type="number"
                          value={vpsCreds.wg_port ?? 51820}
                          placeholder="51820"
                          onChange={(e) =>
                            setVpsCreds({
                              ...vpsCreds,
                              wg_port: e.target.value ? Number(e.target.value) || 51820 : 51820,
                            })
                          }
                          className="w-full px-2.5 py-1 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-rose-500 focus:outline-none"
                        />
                      </div>
                      <button
                        type="button"
                        onClick={() =>
                          setVpsCreds({ ...vpsCreds, wg_port: getRandomInt(21000, 55000) })
                        }
                        className="mt-4 px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs text-rose-300 cursor-pointer"
                        title="Сгенерировать случайный UDP порт WireGuard"
                      >
                        🎲
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>

            {/* Bottom Live SSH Deployment Terminal */}
            <div className="p-3.5 rounded-2xl bg-[#0d1322] border border-slate-800/90 space-y-2 shrink-0 w-full">
              <div className="flex items-center justify-between">
                <span className="text-xs font-semibold text-slate-400 flex items-center gap-2">
                  <Terminal className="w-3.5 h-3.5 text-cyan-400" />
                  Терминал выполнения SSH и журнал развертывания
                </span>
                <button
                  type="button"
                  onClick={() => setVpsLogs([])}
                  className="text-[11px] text-slate-500 hover:text-slate-300 transition cursor-pointer"
                >
                  Очистить
                </button>
              </div>
              <div className="h-32 overflow-y-auto font-mono text-[11px] bg-[#060911] p-2.5 rounded-xl border border-slate-800/80 space-y-1 select-text">
                {vpsLogs.length === 0 ? (
                  <div className="text-slate-600">Терминал готов к выполнению команд...</div>
                ) : (
                  vpsLogs.map((log, index) => (
                    <div
                      key={index}
                      className={`leading-relaxed break-all ${
                        log.includes("ОШИБКА")
                          ? "text-rose-400 font-semibold"
                          : log.includes("Готово!") || log.includes("успешно") || log.includes("CLEAN_OK")
                          ? "text-emerald-400 font-semibold"
                          : log.includes("===")
                          ? "text-cyan-300 font-semibold"
                          : "text-slate-300"
                      }`}
                    >
                      {log}
                    </div>
                  ))
                )}
                <div ref={vpsLogEndRef} />
              </div>
            </div>
          </div>
        )}

        {/* POPUP 4: ЖУРНАЛ ЯДРА SING-BOX */}
        {popupMode === "logs" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <LogsPopup
              status={status}
              coreLogEndRef={coreLogEndRef}
              onExportCoreLogs={handleExportCoreLogs}
              onClose={() => void closePopupWindow()}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 4B: ТЕСТ СОЕДИНЕНИЯ, СКОРОСТЬ И ДИАГНОСТИКА */}
        {popupMode === "speedtest" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <SpeedtestPopup
              status={status}
              speedTestRunning={speedTestRunning}
              speedTestUseVpn={speedTestUseVpn}
              speedTestData={speedTestData}
              speedTestError={speedTestError}
              speedTestCopied={speedTestCopied}
              speedTestSubTab={speedTestSubTab}
              telemetryReport={telemetryReport}
              telemetryLoading={telemetryLoading}
              telemetryCopied={telemetryCopied}
              telemetryExportMsg={telemetryExportMsg}
              telemetryClearConfirm={telemetryClearConfirm}
              setSpeedTestSubTab={setSpeedTestSubTab}
              setSpeedTestUseVpn={setSpeedTestUseVpn}
              setTelemetryExportMsg={setTelemetryExportMsg}
              handleRunSpeedTest={handleRunSpeedTest}
              handleStopSpeedTest={handleStopSpeedTest}
              handleCopySpeedTestReport={handleCopySpeedTestReport}
              loadTelemetryReport={loadTelemetryReport}
              handleTogglePassiveTelemetry={handleTogglePassiveTelemetry}
              handleClearTelemetry={handleClearTelemetry}
              handleExportTelemetry={handleExportTelemetry}
              handleCopyTelemetryComparison={handleCopyTelemetryComparison}
              closePopupWindow={() => closePopupWindow()}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 5: QR-КОД И ПОДКЛЮЧЕНИЕ СМАРТФОНА */}
        {popupMode === "qr" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <QrPopup
              qrModalProfile={qrModalProfile}
              qrDataUrl={qrDataUrl}
              profiles={profiles}
              onSelectProfileForQr={loadQrForProfile}
              onCopyUri={handleCopyUri}
              onDownloadAwgConf={handleDownloadAwgConf}
              onExportEnigmaKeybook={(p) => void handleExportEnigmaKeybook(p)}
              onExportJson={handleExportJson}
              onClose={() => void closePopupWindow()}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 6: РЕДАКТИРОВАНИЕ КОНФИГУРАЦИИ */}
        {popupMode === "edit" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <EditProfilePopup
              closePopupWindow={closePopupWindow}
              editForm={editForm}
              editModeRaw={editModeRaw}
              editRawConf={editRawConf}
              editRawJson={editRawJson}
              editSaving={editSaving}
              editingProfile={editingProfile}
              handleExportEnigmaKeybook={handleExportEnigmaKeybook}
              handleImportEnigmaKeybook={handleImportEnigmaKeybook}
              handleSaveEditedProfile={handleSaveEditedProfile}
              rawTextFormat={rawTextFormat}
              setEditForm={setEditForm}
              setEditModeRaw={setEditModeRaw}
              setEditRawConf={setEditRawConf}
              setEditRawJson={setEditRawJson}
              setRawTextFormat={setRawTextFormat}
              showNotice={showNotice}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 7: РАСШИРЕННАЯ НАСТРОЙКА ПРАВИЛ РАЗДЕЛЬНОГО ТУННЕЛИРОВАНИЯ (ДВОЙНОЕ ОКНО ДЛЯ ОБОИХ РЕЖИМОВ) */}
        {popupMode === "routing_rules" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <RoutingRulesPopup
              addProcessItem={addProcessItem}
              closePopupWindow={closePopupWindow}
              directDomainsText={directDomainsText}
              directIpsText={directIpsText}
              directProcessesList={directProcessesList}
              handleAddInstalledRuApps={handleAddInstalledRuApps}
              handleOpenProcessModal={handleOpenProcessModal}
              handlePickExeFile={handlePickExeFile}
              handlePickFolder={handlePickFolder}
              handleSavePresetFromRulesModal={handleSavePresetFromRulesModal}
              isMobilePlatform={isMobilePlatform}
              manualDirectProcInput={manualDirectProcInput}
              manualProxyProcInput={manualProxyProcInput}
              popupEditPresetId={popupEditPresetId}
              popupRulesTarget={popupRulesTarget}
              presetDraftName={presetDraftName}
              presetNameError={presetNameError}
              presetNameInputRef={presetNameInputRef}
              proxyDomainsText={proxyDomainsText}
              proxyIpsText={proxyIpsText}
              proxyProcessesList={proxyProcessesList}
              removeProcessItem={removeProcessItem}
              routing={routing}
              savingPresetDraft={savingPresetDraft}
              setDirectDomainsText={setDirectDomainsText}
              setDirectIpsText={setDirectIpsText}
              setDirectProcessesList={setDirectProcessesList}
              setManualDirectProcInput={setManualDirectProcInput}
              setManualProxyProcInput={setManualProxyProcInput}
              setPresetDraftName={setPresetDraftName}
              setPresetNameError={setPresetNameError}
              setProxyDomainsText={setProxyDomainsText}
              setProxyIpsText={setProxyIpsText}
              setProxyProcessesList={setProxyProcessesList}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 8: ВЫБОР ИЗ ЗАПУЩЕННЫХ ПРОЦЕССОВ / ПРИЛОЖЕНИЙ */}
        {popupMode === "processes" && (
          <div className="flex-1 flex flex-col overflow-hidden p-4 space-y-3">
            <div className="flex items-center justify-between pb-2.5 border-b border-slate-800 shrink-0">
              <div>
                <h3 className="text-sm font-bold text-white flex items-center gap-2">
                  <Cpu className="w-4 h-4 text-cyan-400" />
                  {isMobilePlatform
                    ? "Выбор установленных приложений Android"
                    : "Выбор из запущенных процессов и их папок"}
                </h3>
                <p className="text-xs text-slate-400 mt-0.5">
                  Добавление в список:{" "}
                  <b className={popupProcTarget === "proxy" ? "text-cyan-300" : "text-emerald-300"}>
                    {popupProcTarget === "proxy" ? "ЧЕРЕЗ VPN" : "МИМО VPN (Напрямую)"}
                  </b>
                </p>
              </div>
              <button
                type="button"
                onClick={loadRunningProcesses}
                className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs text-slate-300 cursor-pointer"
              >
                Обновить
              </button>
            </div>

            <div className="relative shrink-0">
              <Search className="w-4 h-4 text-slate-400 absolute left-3 top-2.5" />
              <input
                type="text"
                placeholder={
                  isMobilePlatform
                    ? "Поиск по названию или ID пакета (например telegram, youtube, chrome)..."
                    : "Поиск по имени процесса или пути (например discord, steam, chrome)..."
                }
                value={procSearch}
                onChange={(e) => setProcSearch(e.target.value)}
                className="w-full pl-9 pr-4 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white focus:border-cyan-500 focus:outline-none select-text"
              />
            </div>

            <div className="flex-1 overflow-y-auto space-y-1.5 pr-1 custom-scrollbar">
              {loadingProcs ? (
                <div className="py-12 text-center text-xs text-slate-400">
                  {isMobilePlatform
                    ? "Сканирование установленных приложений Android..."
                    : "Сканирование запущенных процессов..."}
                </div>
              ) : (
                runningProcs
                  .filter(
                    (p) =>
                      p.name.toLowerCase().includes(procSearch.toLowerCase()) ||
                      p.path.toLowerCase().includes(procSearch.toLowerCase())
                  )
                  .map((proc, i) => {
                    const folderPath =
                      !isMobilePlatform && proc.path.includes("\\")
                        ? proc.path.substring(0, proc.path.lastIndexOf("\\"))
                        : "";
                    const targetList =
                      popupProcTarget === "proxy" ? proxyProcessesList : directProcessesList;
                    const isAlreadyAdded = isMobilePlatform && targetList.includes(proc.path);
                    return (
                      <div
                        key={i}
                        className={`p-2.5 rounded-xl bg-[#0b101d] border flex items-center justify-between gap-3 transition ${
                          isAlreadyAdded
                            ? "border-emerald-500/50 bg-emerald-950/20"
                            : "border-slate-800/80 hover:border-slate-700"
                        }`}
                      >
                        <div className="min-w-0 flex-1">
                          <div className="text-xs font-bold text-white">{proc.name}</div>
                          <div className="text-[10px] text-slate-400 font-mono truncate" title={proc.path}>
                            {proc.path}
                          </div>
                        </div>
                        <div className="flex items-center gap-1.5 shrink-0">
                          <button
                            type="button"
                            onClick={async () => {
                              if (isMobilePlatform) {
                                if (isAlreadyAdded) {
                                  removeProcessItem(popupProcTarget, proc.path, true);
                                  showNotice("info", `Убрано приложение: ${proc.name}`);
                                } else {
                                  addProcessItem(popupProcTarget, proc.path, true);
                                  showNotice("info", `Добавлено приложение: ${proc.name}`);
                                }
                              } else {
                                await invoke("emit_window_event", {
                                  event: "process-picked",
                                  payload: { target: popupProcTarget, item: proc.name },
                                });
                                showNotice("info", `Добавлен процесс: ${proc.name}`);
                              }
                            }}
                            className={`px-2.5 py-1 rounded-lg border text-[11px] font-semibold cursor-pointer transition ${
                              isAlreadyAdded
                                ? "bg-emerald-500/20 hover:bg-rose-500/20 border-emerald-500/40 text-emerald-300"
                                : "bg-indigo-500/20 hover:bg-indigo-500/30 border-indigo-500/30 text-indigo-300"
                            }`}
                          >
                            {isMobilePlatform
                              ? isAlreadyAdded
                                ? "✓ В списке"
                                : "+ Выбрать"
                              : `+ Имя (${proc.name})`}
                          </button>
                          {!isMobilePlatform && folderPath && (
                            <button
                              type="button"
                              onClick={async () => {
                                await invoke("emit_window_event", {
                                  event: "process-picked",
                                  payload: { target: popupProcTarget, item: folderPath },
                                });
                                showNotice("info", `Добавлена вся папка: ${folderPath}`);
                              }}
                              className="px-2.5 py-1 rounded-lg bg-amber-500/20 hover:bg-amber-500/30 border border-amber-500/30 text-[11px] font-semibold text-amber-300 cursor-pointer"
                              title={`Добавить всю папку: ${folderPath}`}
                            >
                              + Папку целиком
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })
              )}
            </div>

            <div className="pt-2 border-t border-slate-800 flex justify-end shrink-0">
              <button
                type="button"
                onClick={async () => {
                  const parentPopup =
                    mobilePopupStackRef.current.length >= 2
                      ? mobilePopupStackRef.current[mobilePopupStackRef.current.length - 2]
                      : null;
                  if (
                    isMobilePlatform &&
                    parentPopup?.mode !== "routing_rules" &&
                    (status.connected || status.is_connecting)
                  ) {
                    await syncAndApplyRoutingImmediately(buildCurrentRoutingObject(), false);
                  }
                  await closePopupWindow();
                }}
                className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
              >
                {isMobilePlatform ? "Готово" : "Закрыть окно"}
              </button>
            </div>
          </div>
        )}

        {/* POPUP 10: ПОДТВЕРЖДЕНИЕ ОЧИСТКИ СЕРВЕРА */}
        {popupMode === "confirm_clean" && (
          <div className="flex-1 flex flex-col justify-between p-5 space-y-3">
            <div className="space-y-3">
              <div className="flex items-center gap-2.5 text-rose-400">
                <AlertTriangle className="w-5 h-5 shrink-0" />
                <h3 className="text-sm font-bold text-white">Подтвердите очистку сервера</h3>
              </div>
              <p className="text-xs text-slate-300 leading-relaxed">
                Удалить <b>sing-box</b>, все ключи и сертификаты с сервера{" "}
                <b>{popupParams.submode || vpsCreds.host || "VPS"}</b>?
              </p>
            </div>
            <div className="flex justify-end gap-2.5 pt-2 border-t border-slate-800">
              <button
                type="button"
                onClick={() => void closePopupWindow()}
                className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-medium text-slate-200 cursor-pointer"
              >
                Отмена
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (isMobilePlatform) {
                    await closePopupWindow();
                    void handleCleanVpsRef.current();
                  } else {
                    await invoke("emit_window_event", {
                      event: "confirm-clean-vps",
                      payload: {},
                    });
                    await closePopupWindow();
                  }
                }}
                className="px-4 py-1.5 rounded-xl bg-rose-600 hover:bg-rose-500 text-xs font-bold text-white cursor-pointer keep-white"
              >
                Да, очистить
              </button>
            </div>
          </div>
        )}

        {/* POPUP 11: УПРАВЛЕНИЕ VPS (СНАЧАЛА КОМПАКТНОЕ ОКНО ВХОДА, ЗАТЕМ ОКНО УПРАВЛЕНИЯ) */}
        {popupMode === "vps_admin" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <VpsAdminPopup
              adminLoginLoading={adminLoginLoading}
              buildVpsConfigEntries={buildVpsConfigEntries}
              confirmDeleteContainerId={confirmDeleteContainerId}
              containerBusyId={containerBusyId}
              copiedId={copiedId}
              copiedMultiId={copiedMultiId}
              creatingDevice={creatingDevice}
              customSshPubKeyInput={customSshPubKeyInput}
              deletingMultiGroupId={deletingMultiGroupId}
              deviceNameInput={deviceNameInput}
              expandedMultiGroupIds={expandedMultiGroupIds}
              generatedSshKey={generatedSshKey}
              getVpsKeyActivity={getVpsKeyActivity}
              getVpsProfileStableKey={getVpsProfileStableKey}
              handleApplyVpsTrafficFilter={handleApplyVpsTrafficFilter}
              handleCheckVpsTrafficFilterTarget={handleCheckVpsTrafficFilterTarget}
              handleCopyMultiUris={handleCopyMultiUris}
              handleCopyUri={handleCopyUri}
              handleCreateDeviceKey={handleCreateDeviceKey}
              handleDeleteMultiGroup={handleDeleteMultiGroup}
              handleDeleteProfile={handleDeleteProfile}
              handleDownloadAwgConf={handleDownloadAwgConf}
              handleExportEnigmaKeybook={handleExportEnigmaKeybook}
              handleExportJson={handleExportJson}
              handleExportMultiJson={handleExportMultiJson}
              handleExportMultiZip={handleExportMultiZip}
              handleFormatVpsFromAdmin={handleFormatVpsFromAdmin}
              handleGenerateSshKey={handleGenerateSshKey}
              handleImportSshKeyFile={handleImportSshKeyFile}
              handleInstallSshKeyToVps={handleInstallSshKeyToVps}
              handleLoadVpsTrafficFilter={handleLoadVpsTrafficFilter}
              handleLoginVpsAdmin={handleLoginVpsAdmin}
              handleLogoutVpsAdmin={handleLogoutVpsAdmin}
              handleManageContainer={handleManageContainer}
              handleOpenQrModal={handleOpenQrModal}
              handleOpenVpsSystemTerminal={handleOpenVpsSystemTerminal}
              handleOpenVpsTrafficFilter={handleOpenVpsTrafficFilter}
              handlePinMultiGroupOnPc={handlePinMultiGroupOnPc}
              handlePinProfileOnPc={handlePinProfileOnPc}
              handleRemoveVpsSshKey={handleRemoveVpsSshKey}
              handleReplaceVpsIp={handleReplaceVpsIp}
              handleRunVpsConsoleCmd={handleRunVpsConsoleCmd}
              handleToggleVpsAntiSleep={handleToggleVpsAntiSleep}
              handleToggleVpsQemuAgent={handleToggleVpsQemuAgent}
              handleToggleVpsSshPasswordAuth={handleToggleVpsSshPasswordAuth}
              handleToggleVpsUfw={handleToggleVpsUfw}
              isLightTheme={isLightTheme}
              isMobilePlatform={isMobilePlatform}
              isServerProfilePinnedOnPc={isServerProfilePinnedOnPc}
              isVpsAdmin={isVpsAdmin}
              lastCreatedKeys={lastCreatedKeys}
              newKeyIpv6Host={newKeyIpv6Host}
              newKeyUseIpv6={newKeyUseIpv6}
              openPopupWindow={openPopupWindow}
              profiles={profiles}
              renderProtocolBadge={renderProtocolBadge}
              renderVpsKeyLiveBadge={renderVpsKeyLiveBadge}
              replaceIpBusy={replaceIpBusy}
              replaceIpResult={replaceIpResult}
              replaceNewIp={replaceNewIp}
              replaceOldIp={replaceOldIp}
              selectContainerAvailableProtocols={selectContainerAvailableProtocols}
              selectedAdminContainerId={selectedAdminContainerId}
              selectedDeviceProtocols={selectedDeviceProtocols}
              setConfirmDeleteContainerId={setConfirmDeleteContainerId}
              setCustomSshPubKeyInput={setCustomSshPubKeyInput}
              setDeviceNameInput={setDeviceNameInput}
              setExpandedMultiGroupIds={setExpandedMultiGroupIds}
              setNewKeyIpv6Host={setNewKeyIpv6Host}
              setNewKeyUseIpv6={setNewKeyUseIpv6}
              setReplaceNewIp={setReplaceNewIp}
              setReplaceOldIp={setReplaceOldIp}
              setSelectedAdminContainerId={setSelectedAdminContainerId}
              setSelectedDeviceProtocols={setSelectedDeviceProtocols}
              setShowReplaceIpPanel={setShowReplaceIpPanel}
              setShowSshKeysPanel={setShowSshKeysPanel}
              setShowSshPassphrase={setShowSshPassphrase}
              setShowVpsConsolePanel={setShowVpsConsolePanel}
              setShowVpsPassword={setShowVpsPassword}
              setSshDisablePassOnInstall={setSshDisablePassOnInstall}
              setSshKeyComment={setSshKeyComment}
              setSshKeyGenPassphrase={setSshKeyGenPassphrase}
              setVpsAdminView={setVpsAdminView}
              setVpsConsoleEntries={setVpsConsoleEntries}
              setVpsConsoleHistoryIdx={setVpsConsoleHistoryIdx}
              setVpsConsoleInput={setVpsConsoleInput}
              setVpsCreds={setVpsCreds}
              setVpsFilterAllowDomainsText={setVpsFilterAllowDomainsText}
              setVpsFilterAllowIpsText={setVpsFilterAllowIpsText}
              setVpsFilterBlockDomainsText={setVpsFilterBlockDomainsText}
              setVpsFilterBlockIpsText={setVpsFilterBlockIpsText}
              setVpsFilterCheckInput={setVpsFilterCheckInput}
              setVpsFilterDraft={setVpsFilterDraft}
              setVpsLiveMonitor={setVpsLiveMonitor}
              showNotice={showNotice}
              showReplaceIpPanel={showReplaceIpPanel}
              showSshKeysPanel={showSshKeysPanel}
              showSshPassphrase={showSshPassphrase}
              showVpsConsolePanel={showVpsConsolePanel}
              showVpsPassword={showVpsPassword}
              sshDisablePassOnInstall={sshDisablePassOnInstall}
              sshKeyComment={sshKeyComment}
              sshKeyGenPassphrase={sshKeyGenPassphrase}
              status={status}
              syncedServerProfiles={syncedServerProfiles}
              toggleDeviceProtocol={toggleDeviceProtocol}
              vpsAdminView={vpsAdminView}
              vpsAntiSleepBusy={vpsAntiSleepBusy}
              vpsAntiSleepEnabled={vpsAntiSleepEnabled}
              vpsBlockRuEnabled={vpsBlockRuEnabled}
              vpsConsoleBusy={vpsConsoleBusy}
              vpsConsoleCwd={vpsConsoleCwd}
              vpsConsoleEndRef={vpsConsoleEndRef}
              vpsConsoleEntries={vpsConsoleEntries}
              vpsConsoleHistory={vpsConsoleHistory}
              vpsConsoleHistoryIdx={vpsConsoleHistoryIdx}
              vpsConsoleInput={vpsConsoleInput}
              vpsContainers={vpsContainers}
              vpsCreds={vpsCreds}
              vpsDetectedIpv4={vpsDetectedIpv4}
              vpsDetectedIpv6={vpsDetectedIpv6}
              vpsFilterAllowDomainsText={vpsFilterAllowDomainsText}
              vpsFilterAllowIpsText={vpsFilterAllowIpsText}
              vpsFilterApplying={vpsFilterApplying}
              vpsFilterBlockDomainsText={vpsFilterBlockDomainsText}
              vpsFilterBlockIpsText={vpsFilterBlockIpsText}
              vpsFilterCheckBusy={vpsFilterCheckBusy}
              vpsFilterCheckInput={vpsFilterCheckInput}
              vpsFilterCheckResult={vpsFilterCheckResult}
              vpsFilterDraft={vpsFilterDraft}
              vpsFilterLoading={vpsFilterLoading}
              vpsFilterStatus={vpsFilterStatus}
              vpsFilterUpdatingZones={vpsFilterUpdatingZones}
              vpsLiveMonitor={vpsLiveMonitor}
              vpsLiveTicking={vpsLiveTicking}
              vpsMultiGroups={vpsMultiGroups}
              vpsQemuAgentActive={vpsQemuAgentActive}
              vpsQemuAgentBusy={vpsQemuAgentBusy}
              vpsSshAuthorizedKeys={vpsSshAuthorizedKeys}
              vpsSshKeysBusy={vpsSshKeysBusy}
              vpsSshPasswordAuthEnabled={vpsSshPasswordAuthEnabled}
              vpsSshRecentLogins={vpsSshRecentLogins}
              vpsSshSecurityWarnings={vpsSshSecurityWarnings}
              vpsUfwBusy={vpsUfwBusy}
              vpsUfwEnabled={vpsUfwEnabled}
              vpsFormatting={vpsFormatting}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* POPUP 12: ОФОРМЛЕНИЕ ПОДПИСКИ PREMIUM */}
        {popupMode === "premium_buy" && (
          <LazyErrorBoundary
            resetKey={`${popupMode ?? ""}|${popupParams.profileId ?? ""}|${popupParams.submode ?? ""}|${popupParams.nonce ?? 0}`}
            onError={!overlayMode ? () => void invoke("show_popup_window_ready").catch(() => {}) : undefined}
          >
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <PremiumBuyPopup
              premium={premiumState}
              isLightTheme={isLightTheme}
              onPremiumUpdated={(next) => {
                setPremiumState(next);
              }}
              onClose={() => void closePopupWindow()}
            />
            <PopupReadySignal enabled={!overlayMode} />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {!overlayMode &&
          (popupMode === "key" ||
            popupMode === "vps" ||
            popupMode === "processes" ||
            popupMode === "confirm_clean") && <PopupReadySignal enabled />}

      </div>
    );
  };

  if (!isMobilePlatform && popupMode && allPopupModes.includes(popupMode)) {
    return renderPopupScreen(false);
  }

  return (
    <div
      data-theme={currentTheme.id}
      data-theme-mode={isLightTheme ? "light" : "dark"}
      data-window-inactive={!isMobilePlatform && !windowFocused ? "true" : undefined}
      style={{
        ...cssVarsStyle,
      }}
      className={`flex ${isMobilePlatform ? "flex-col" : ""} h-screen w-screen overflow-hidden ${
        isLightTheme ? "text-slate-900" : "text-slate-100"
      } select-none bg-[#090d16] transition-opacity duration-150 relative`}
    >
      {/* Compact / Expandable Left Sidebar - Desktop Only */}
      {!isMobilePlatform && (
        <aside
          style={{
            borderRightColor: "var(--border-card)",
          }}
          className="relative flex-1 min-w-[60px] max-w-[180px] pl-[9px] pr-[8px] bg-[#0d1322] border-r flex flex-col justify-between pt-[18px] pb-2.5 select-none z-30"
        >
            {/* Edge Pull-Tab Flag to Expand / Collapse Sidebar */}
            <button
              type="button"
              onClick={() => void handleToggleSidebar()}
              title={sidebarExpanded ? t.sidebarCollapse : t.sidebarExpand}
              aria-label={sidebarExpanded ? t.sidebarCollapse : t.sidebarExpand}
              aria-expanded={sidebarExpanded}
              className="nv-sidebar-flag group absolute left-full top-1/2 -translate-y-1/2 z-40 w-[10px] hover:w-[13px] h-[108px] rounded-r-lg border border-l-0 flex items-center justify-center cursor-pointer transition-[width,background-color,border-color,color] duration-200 focus:outline-none"
            >
              <span
                className={`nv-sidebar-flag-arrow flex items-center justify-center transition-transform duration-200 ease-out ${
                  sidebarExpanded ? "rotate-180" : "rotate-0"
                }`}
              >
                <ChevronRight className="w-3 h-3 stroke-[2.4]" />
              </span>
            </button>

            <div className="flex flex-col items-stretch w-full">
              {/* Vertical Navigation Column (Logo = Home + 6 sections) */}
              <nav className="relative flex flex-col items-stretch gap-1.5 w-full">
                {/* Unified Sliding & Resizing Active Tab Pill (same acrylic-style pill across all themes) */}
                {!sidebarMounted &&
                  (() => {
                    const navOrder = [
                      "dashboard",
                      "premium",
                      "profiles",
                      "routing",
                      "vps",
                      "settings",
                      "about",
                    ];
                    const idx = Math.max(0, navOrder.indexOf(activeTab));
                    const isHome = idx === 0;
                    // Home slot is 58px tall (40px logo + 9px top/bottom air); other slots are 40px with 6px gap
                    const topOffset = isHome ? 0 : 58 + 6 + (idx - 1) * 46;
                    if (currentTheme.isAcrylic) {
                      return (
                        <div
                          style={{
                            transform: `translateY(${topOffset}px)`,
                            height: isHome ? "58px" : "40px",
                            transition:
                              "transform 300ms cubic-bezier(0.22, 1, 0.36, 1), height 240ms cubic-bezier(0.22, 1, 0.36, 1)",
                          }}
                          className="pointer-events-none absolute top-0 -left-1 -right-1 rounded-xl bg-white/[0.09] border border-white/[0.22] shadow-[inset_0_1px_0_rgba(255,255,255,0.18)] z-0"
                        />
                      );
                    }
                    const homeIsLive = status.connected || status.is_connecting;
                    const homeProtoMeta = getProtocolMeta(
                      status.active_protocol || selectedProfile?.protocol || ""
                    );
                    const pillSurfaceStyle: React.CSSProperties =
                      isHome && homeIsLive
                        ? {
                            background: homeProtoMeta.gradient || homeProtoMeta.bg,
                            borderColor: homeProtoMeta.border,
                            boxShadow: `0 0 14px ${homeProtoMeta.accent}33, inset 0 1px 0 ${homeProtoMeta.accent}22`,
                          }
                        : activeTab === "premium"
                        ? {
                            backgroundColor: "rgba(245, 158, 11, 0.14)",
                            borderColor: isLightTheme
                              ? "rgba(217, 119, 6, 0.40)"
                              : "rgba(251, 191, 36, 0.35)",
                            boxShadow: isLightTheme
                              ? "inset 0 1px 0 rgba(255, 255, 255, 0.72)"
                              : "inset 0 1px 0 rgba(255, 255, 255, 0.12)",
                          }
                        : {
                            backgroundColor: "var(--color-accent-bg)",
                            borderColor: "var(--color-accent-border)",
                            boxShadow: isLightTheme
                              ? "inset 0 1px 0 rgba(255, 255, 255, 0.75)"
                              : "inset 0 1px 0 rgba(255, 255, 255, 0.16)",
                          };
                    return (
                      <div
                        style={{
                          transform: `translateY(${topOffset}px)`,
                          height: isHome ? "58px" : "40px",
                          transition:
                            "transform 300ms cubic-bezier(0.22, 1, 0.36, 1), height 240ms cubic-bezier(0.22, 1, 0.36, 1), background-color 200ms ease, border-color 200ms ease",
                          ...pillSurfaceStyle,
                        }}
                        className="pointer-events-none absolute top-0 -left-1 -right-1 rounded-xl border z-0"
                      />
                    );
                  })()}

                {/* 0. App Brand Logo = Home Button (no border when off; protocol-colored glow border when connected) */}
                {(() => {
                  const isLive = status.connected || status.is_connecting;
                  const isPulsing =
                    status.is_connecting || (status.connected && status.is_handshaking);
                  const protoMeta = getProtocolMeta(
                    status.active_protocol || selectedProfile?.protocol || ""
                  );
                  const ringBg = isLive
                    ? protoMeta.isHybrid && protoMeta.gradientLine
                      ? protoMeta.gradientLine
                      : protoMeta.accent
                    : "transparent";
                  const ringGlow = isLive
                    ? `0 0 ${activeTab === "dashboard" ? "18px" : "14px"} ${protoMeta.accent}cc`
                    : "none";
                  const liveTextColor = isLightTheme ? protoMeta.accent : protoMeta.text;
                  const expandedLiveStyle: React.CSSProperties | undefined = sidebarMounted
                    ? isLive
                      ? {
                          background: protoMeta.gradient || protoMeta.bg,
                          borderColor: protoMeta.border,
                          boxShadow:
                            activeTab === "dashboard"
                              ? `0 0 18px ${protoMeta.accent}44, inset 0 0 12px ${protoMeta.accent}22`
                              : `0 0 12px ${protoMeta.accent}28`,
                          color: liveTextColor,
                        }
                      : activeTab === "dashboard"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                    : isLive && activeTab !== "dashboard"
                    ? {
                        background: protoMeta.bg,
                        boxShadow: `0 0 14px ${protoMeta.accent}33`,
                      }
                    : undefined;
                  const connStatusLine = status.connected
                    ? status.is_handshaking
                      ? language === "en"
                        ? "Handshaking..."
                        : "Рукопожатие..."
                      : language === "en"
                      ? "Connected"
                      : "Подключён"
                    : status.is_connecting
                    ? language === "en"
                      ? "Connecting..."
                      : "Подключение..."
                    : language === "en"
                    ? "Disconnected"
                    : "Отключён";
                  const connProtoLine =
                    status.connected && !status.is_handshaking ? protoMeta.label : null;
                  const connTooltip = connProtoLine
                    ? `${connStatusLine} • ${connProtoLine}`
                    : connStatusLine;
                  return (
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTab("dashboard");
                      }}
                      style={expandedLiveStyle}
                      className={`relative z-10 w-full h-[58px] rounded-xl border border-transparent flex items-center shrink-0 cursor-pointer transition-[background-color,color,box-shadow] duration-200 ${
                        sidebarMounted
                          ? isLive
                            ? ""
                            : activeTab === "dashboard"
                            ? "text-cyan-300"
                            : "text-slate-200 hover:bg-slate-800/50"
                          : ""
                      }`}
                      title={`NeuroVeil VPN v${APP_VERSION} — ${t.navDashboard} (${connTooltip})`}
                    >
                      <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                        <span
                          style={{
                            background: ringBg,
                            boxShadow: ringGlow,
                          }}
                          className={`w-9 h-9 rounded-xl p-[2px] flex items-center justify-center transition-transform duration-200 ease-out ${
                            activeTab === "dashboard" && !sidebarMounted
                              ? "scale-[1.08]"
                              : "scale-100"
                          } ${isPulsing ? "animate-pulse" : ""}`}
                        >
                          <span className="w-full h-full rounded-[10px] overflow-hidden bg-[#0c1220] flex items-center justify-center">
                            <img
                              src={appIconLogo}
                              alt="NeuroVeil VPN"
                              className="w-full h-full object-cover pointer-events-none"
                            />
                          </span>
                        </span>
                      </span>
                      {sidebarMounted && (
                        <span
                          className={`flex flex-col items-start justify-center min-w-0 flex-1 overflow-hidden pl-1.5 pr-2 transition-opacity duration-200 ${
                            sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                          }`}
                        >
                          <span
                            style={isLive ? { color: liveTextColor } : undefined}
                            className="text-[12.5px] font-semibold leading-[1.15] truncate w-full text-left"
                          >
                            {t.navDashboard}
                          </span>
                          <span className="flex items-center gap-1.5 min-w-0 w-full mt-0.5">
                            {isLive && (
                              <span
                                style={{
                                  backgroundColor: protoMeta.accent,
                                  boxShadow: `0 0 6px ${protoMeta.accent}`,
                                }}
                                className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                                  isPulsing ? "animate-ping" : ""
                                }`}
                              />
                            )}
                            <span
                              style={isLive ? { color: liveTextColor, opacity: 0.92 } : undefined}
                              className="text-[10.5px] opacity-75 leading-[1.15] truncate text-left"
                            >
                              {connStatusLine}
                            </span>
                          </span>
                          {connProtoLine && (
                            <span
                              style={{ color: liveTextColor, opacity: 0.85 }}
                              className="text-[10px] font-medium leading-[1.15] whitespace-nowrap mt-0.5 text-left"
                            >
                              {connProtoLine}
                            </span>
                          )}
                        </span>
                      )}
                    </button>
                  );
                })()}

                {/* 1. Премиум подписка */}
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab("premium");
                  }}
                  style={
                    sidebarMounted && activeTab === "premium"
                      ? {
                          backgroundColor: "rgba(245, 158, 11, 0.14)",
                          borderColor: "rgba(251, 191, 36, 0.35)",
                        }
                      : undefined
                  }
                  title={
                    premiumState.status === "active"
                      ? `Премиум (${activePremiumSubForMenu?.plan_name || premiumState.plan_name || "Активен"} • ${livePremiumBadgeText})`
                      : "Премиум подписка"
                  }
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 cursor-pointer ${
                    activeTab === "premium"
                      ? "text-amber-300"
                      : "text-amber-400/80 hover:text-amber-300 hover:bg-amber-500/10"
                  }`}
                >
                  <span className="relative w-10 h-10 shrink-0 flex items-center justify-center">
                    <Crown
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "premium" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                    {premiumState.status === "active" && !sidebarMounted && (
                      <span className="absolute top-1.5 right-1.5 w-2 h-2 rounded-full bg-amber-400 shadow-[0_0_6px_#fbbf24]" />
                    )}
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`flex items-center justify-between gap-2 min-w-0 flex-1 overflow-hidden pl-1 pr-2 transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      <span className="text-[12.5px] font-medium whitespace-nowrap truncate">
                        {t.navPremium}
                      </span>
                      {premiumState.status === "active" && (
                        <span className="text-[10px] font-mono px-1.5 py-0.5 rounded-md bg-amber-500/20 text-amber-300 shrink-0">
                          {livePremiumBadgeText}
                        </span>
                      )}
                    </span>
                  )}
                </button>

                {/* 2. Ключи (Неактивна, если нет добавленных туннелей или VPS) */}
                <button
                  type="button"
                  disabled={!hasTunnelsOrVps}
                  onClick={() => {
                    if (!hasTunnelsOrVps) return;
                    setActiveTab("profiles");
                  }}
                  style={
                    sidebarMounted && hasTunnelsOrVps && activeTab === "profiles"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                  }
                  title={
                    hasTunnelsOrVps
                      ? `${t.navProfiles} (${totalVisibleTunnelCount})`
                      : `${t.navProfiles} (${language === "en" ? "Add a key or VPS first" : "Сначала добавьте ключ или VPS"})`
                  }
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 ${
                    !hasTunnelsOrVps
                      ? "text-slate-600 opacity-35 cursor-not-allowed"
                      : activeTab === "profiles"
                      ? "text-cyan-300 cursor-pointer"
                      : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/50 cursor-pointer"
                  }`}
                >
                  <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                    <Layers
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "profiles" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`text-[12.5px] font-medium whitespace-nowrap truncate flex-1 overflow-hidden pl-1 pr-2 text-left transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      {t.navProfiles}
                    </span>
                  )}
                </button>

                {/* 3. Раздельное туннелирование (Неактивна, если нет добавленных туннелей или VPS) */}
                <button
                  type="button"
                  disabled={!hasTunnelsOrVps}
                  onClick={() => {
                    if (!hasTunnelsOrVps) return;
                    if (selectedProfileId) switchRoutingProfile(selectedProfileId);
                    setActiveTab("routing");
                  }}
                  style={
                    sidebarMounted && hasTunnelsOrVps && activeTab === "routing"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                  }
                  title={
                    hasTunnelsOrVps
                      ? "Раздельное туннелирование"
                      : "Раздельное туннелирование (Сначала добавьте туннель или VPS)"
                  }
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 ${
                    !hasTunnelsOrVps
                      ? "text-slate-600 opacity-35 cursor-not-allowed"
                      : activeTab === "routing"
                      ? "text-cyan-300 cursor-pointer"
                      : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/50 cursor-pointer"
                  }`}
                >
                  <span className="relative w-10 h-10 shrink-0 flex items-center justify-center">
                    <Globe
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "routing" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`text-[12.5px] font-medium whitespace-nowrap truncate flex-1 overflow-hidden pl-1 pr-2 text-left transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      {t.navRouting}
                    </span>
                  )}
                </button>

                {/* 4. Добавление и Автодеплой (Добавление конфиг-файлов, ключей и Автодеплой VPS) */}
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab("vps");
                  }}
                  style={
                    sidebarMounted && activeTab === "vps"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                  }
                  title="Добавление конфигураций и Автодеплой VPS"
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 cursor-pointer ${
                    activeTab === "vps"
                      ? "text-cyan-300"
                      : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/50"
                  }`}
                >
                  <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                    <Server
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "vps" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`text-[12.5px] font-medium whitespace-nowrap truncate flex-1 overflow-hidden pl-1 pr-2 text-left transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      {t.navVps}
                    </span>
                  )}
                </button>

                {/* 5. Настройки */}
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab("settings");
                  }}
                  style={
                    sidebarMounted && activeTab === "settings"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                  }
                  title={t.navSettings}
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 cursor-pointer ${
                    activeTab === "settings"
                      ? "text-cyan-300"
                      : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/50"
                  }`}
                >
                  <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                    <Settings
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "settings" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`text-[12.5px] font-medium whitespace-nowrap truncate flex-1 overflow-hidden pl-1 pr-2 text-left transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      {t.navSettings}
                    </span>
                  )}
                </button>

                {/* 6. О приложении */}
                <button
                  type="button"
                  onClick={() => {
                    setActiveTab("about");
                  }}
                  style={
                    sidebarMounted && activeTab === "about"
                      ? {
                          backgroundColor: "var(--color-accent-bg)",
                          borderColor: "var(--color-accent-border)",
                        }
                      : undefined
                  }
                  title={
                    updateInfo?.has_update
                      ? `${t.navAbout} — Доступно обновление v${updateInfo.latest_version}`
                      : t.navAbout
                  }
                  className={`relative z-10 w-full h-10 rounded-xl border border-transparent flex items-center transition-[background-color,color] duration-200 cursor-pointer ${
                    updateInfo?.has_update
                      ? "text-amber-400 drop-shadow-[0_0_8px_rgba(251,191,36,0.75)]"
                      : activeTab === "about"
                      ? "text-cyan-300"
                      : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/50"
                  }`}
                >
                  <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                    <Info
                      className={`w-5 h-5 shrink-0 transition-transform duration-200 ease-out ${
                        activeTab === "about" && !sidebarMounted
                          ? "scale-[1.22]"
                          : "scale-100"
                      }`}
                    />
                  </span>
                  {sidebarMounted && (
                    <span
                      className={`flex items-center justify-between gap-2 min-w-0 flex-1 overflow-hidden pl-1 pr-2 transition-opacity duration-200 ${
                        sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                      }`}
                    >
                      <span className="text-[12.5px] font-medium whitespace-nowrap truncate">
                        {t.navAbout}
                      </span>
                      {updateInfo?.has_update && (
                        <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded-md bg-amber-500/20 text-amber-300 shrink-0">
                          v{updateInfo.latest_version}
                        </span>
                      )}
                    </span>
                  )}
                </button>
              </nav>
            </div>

            {/* Bottom Controls: Speedtest & Core Status */}
            <div data-tour="sidebar-tools" className="flex flex-col items-stretch gap-1.5 w-full">
              <button
                type="button"
                onClick={() => {
                  void openPopupWindow("speedtest");
                }}
                className="w-full h-10 rounded-xl border border-transparent bg-transparent hover:bg-slate-800/50 text-slate-300 hover:text-cyan-300 flex items-center cursor-pointer transition-[background-color,color] duration-200 group"
                title="Тест соединения: скорость (мин/макс), пинг, джиттер и диагностика"
              >
                <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                  <Gauge className="w-[18px] h-[18px] text-cyan-400 group-hover:scale-110 transition-transform" />
                </span>
                {sidebarMounted && (
                  <span
                    className={`text-[12px] font-medium whitespace-nowrap truncate overflow-hidden pl-1 pr-2 transition-opacity duration-200 ${
                      sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                    }`}
                  >
                    {t.navSpeedtest}
                  </span>
                )}
              </button>

              <button
                type="button"
                onClick={() => {
                  if (!status.singbox_installed) {
                    handleDownloadCore();
                  } else {
                    void openPopupWindow("logs");
                  }
                }}
                className="w-full h-10 rounded-xl border border-transparent bg-transparent hover:bg-slate-800/50 flex items-center cursor-pointer transition-[background-color,color] duration-200"
                title={`Ядро sing-box: ${
                  status.singbox_installed
                    ? "Готово (" + (status.singbox_version || "") + ") — Нажмите для просмотра логов"
                    : "Не скачано — Нажмите для загрузки"
                }`}
              >
                <span className="w-10 h-10 shrink-0 flex items-center justify-center">
                  <span
                    className={`w-2.5 h-2.5 rounded-full ${
                      status.singbox_installed
                        ? "bg-emerald-400 shadow-[0_0_8px_#34d399]"
                        : "bg-amber-400 shadow-[0_0_8px_#fbbf24]"
                    }`}
                  />
                </span>
                {sidebarMounted && (
                  <span
                    className={`flex flex-col items-start min-w-0 flex-1 overflow-hidden pl-1 pr-2 transition-opacity duration-200 ${
                      sidebarExpanded ? "opacity-100 delay-75" : "opacity-0"
                    }`}
                  >
                    <span className="text-[12px] font-medium whitespace-nowrap truncate leading-tight">
                      {t.navCore}
                    </span>
                    <span className="text-[10px] font-mono opacity-65 whitespace-nowrap truncate leading-tight mt-0.5">
                      {status.singbox_installed ? t.coreInstalled : t.coreRequired} • v
                      {APP_VERSION}
                    </span>
                  </span>
                )}
              </button>
            </div>
        </aside>
      )}

      {/* Main Content Area (Desktop Window or Mobile Screen) */}
      <main
        style={isMobilePlatform ? undefined : { width: "min(400px, calc(100vw - 60px))" }}
        className={`${
          isMobilePlatform ? "flex-1" : "shrink-0"
        } flex flex-col min-w-0 min-h-0 h-full overflow-hidden relative bg-[#090d16]`}
      >
        {/* Mobile Top Header Bar */}
        {isMobilePlatform && (
          <header
            style={{
              backgroundColor: "var(--bg-sidebar)",
              borderBottomColor: "var(--color-accent-border)",
            }}
            className="mobile-safe-top px-3 pb-2 border-b flex items-center justify-between gap-2 shrink-0 select-none z-30"
          >
            <div
              onClick={() => setActiveTab("dashboard")}
              className="flex items-center gap-2 min-w-0 cursor-pointer"
            >
              {(() => {
                const isLive = status.connected || status.is_connecting;
                const isPulsing =
                  status.is_connecting || (status.connected && status.is_handshaking);
                const protoMeta = getProtocolMeta(
                  status.active_protocol || selectedProfile?.protocol || ""
                );
                const ringBg = isLive
                  ? protoMeta.isHybrid && protoMeta.gradientLine
                    ? protoMeta.gradientLine
                    : protoMeta.accent
                  : "transparent";
                const ringGlow = isLive ? `0 0 10px ${protoMeta.accent}b3` : "none";
                return (
                  <div
                    style={{
                      background: ringBg,
                      boxShadow: ringGlow,
                    }}
                    className={`w-8 h-8 rounded-xl p-[2px] flex items-center justify-center shrink-0 transition-all duration-200 ${
                      isPulsing ? "animate-pulse" : ""
                    }`}
                  >
                    <div className="w-full h-full rounded-[9px] overflow-hidden bg-[#0c1220] flex items-center justify-center">
                      <img
                        src={appIconLogo}
                        alt="NeuroVeil VPN"
                        className="w-full h-full object-cover pointer-events-none"
                      />
                    </div>
                  </div>
                );
              })()}
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <span className="text-xs font-extrabold tracking-tight text-white truncate">
                    NeuroVeil VPN
                  </span>
                </div>
                <div className="text-[10px] text-slate-400 flex items-center gap-1.5 min-w-0">
                  <span
                    className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                      status.connected
                        ? status.is_handshaking
                          ? "bg-amber-400 animate-ping"
                          : "bg-emerald-400 shadow-[0_0_6px_#34d399]"
                        : status.is_connecting
                        ? "bg-amber-400 animate-ping"
                        : "bg-slate-500"
                    }`}
                  />
                  <span className="truncate">
                    {status.connected
                      ? status.is_handshaking
                        ? "Рукопожатие..."
                        : status.active_profile_name || "Подключён"
                      : status.is_connecting
                      ? "Подключение..."
                      : selectedProfile?.name || "Отключён"}
                  </span>
                </div>
              </div>
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => void handleScanQrCode()}
                className="px-2 py-1.5 rounded-xl bg-cyan-500/15 border border-cyan-500/45 hover:border-cyan-400 text-cyan-300 flex items-center gap-1 text-[10px] font-bold cursor-pointer transition"
                title="Сканировать QR-код"
              >
                <ScanLine className="w-3.5 h-3.5 text-cyan-400" />
                <span>QR</span>
              </button>
              <button
                type="button"
                onClick={() => void openPopupWindow("speedtest")}
                className="px-2 py-1.5 rounded-xl bg-[#131c31]/90 border border-slate-800 hover:border-cyan-500/50 text-cyan-300 flex items-center gap-1 text-[10px] font-bold cursor-pointer transition"
                title="Тест соединения"
              >
                <Gauge className="w-3.5 h-3.5 text-cyan-400" />
                <span>ТЕСТ</span>
              </button>
              <button
                type="button"
                onClick={() => void openPopupWindow("logs")}
                className="px-2 py-1.5 rounded-xl bg-[#131c31]/90 border border-slate-800 hover:border-slate-700 text-slate-300 flex items-center gap-1 text-[10px] font-mono cursor-pointer transition"
                title="Журнал ядра libbox"
              >
                <span
                  className={`w-2 h-2 rounded-full shrink-0 ${
                    status.singbox_installed
                      ? "bg-emerald-400 shadow-[0_0_6px_#34d399]"
                      : "bg-amber-400"
                  }`}
                />
                <span>libbox</span>
              </button>
            </div>
          </header>
        )}

        {/* Seamless Transparent Drag Bar + Window Controls (Desktop Only) */}
        {!isMobilePlatform && (
          <header className="h-7 w-full flex items-center justify-end px-2.5 pt-1 shrink-0 select-none cursor-default z-30 bg-transparent">
            <div
              className="flex-1 h-full min-w-0 cursor-default"
              onMouseDown={handleMouseDownDrag}
              data-tauri-drag-region
            />

            {/* Window Control Buttons */}
            <div
              className="flex items-center space-x-1 shrink-0 -mr-1 z-40 relative"
              data-tauri-drag-region="false"
              onMouseDown={(e) => e.stopPropagation()}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => e.stopPropagation()}
            >
              <button
                type="button"
                data-tauri-drag-region="false"
                onMouseDown={(e) => e.stopPropagation()}
                onClick={async (e) => {
                  e.stopPropagation();
                  try {
                    await invoke("app_minimize");
                  } catch (err) {
                    console.error("Minimize error:", err);
                  }
                }}
                className="w-7 h-6 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-white/10 transition cursor-pointer"
                title={t.minimize}
              >
                <Minus className="w-3.5 h-3.5 pointer-events-none" />
              </button>
              <button
                type="button"
                data-tauri-drag-region="false"
                onMouseDown={(e) => e.stopPropagation()}
                onClick={async (e) => {
                  e.stopPropagation();
                  await closePopupWindow();
                }}
                className="w-7 h-6 flex items-center justify-center rounded-md text-slate-400 hover:text-white hover:bg-rose-600 transition cursor-pointer"
                title={t.close}
              >
                <X className="w-3.5 h-3.5 pointer-events-none" />
              </button>
            </div>
          </header>
        )}

        {/* Toast Banner - Bottom Edge, Smooth Slide Up/Down */}
        {toast && (
          <div
            key={toastSeq}
            className={`toast-notice absolute ${
              isMobilePlatform ? "bottom-[70px]" : "bottom-3"
            } left-2.5 right-2.5 z-[70] flex items-center justify-between gap-2 px-3 py-2.5 rounded-xl shadow-2xl border text-xs font-semibold backdrop-blur-md ${
              toastClosing ? "toast-exit" : "toast-enter"
            } ${
              toast.type === "success"
                ? "bg-emerald-700/95 border-emerald-400 text-white shadow-emerald-500/30"
                : toast.type === "error"
                ? "bg-rose-700/95 border-rose-400 text-white shadow-rose-500/30"
                : "bg-slate-900/95 border-cyan-400 text-cyan-100 shadow-cyan-500/30"
            }`}
          >
            <div className="flex items-center gap-2 min-w-0">
              {toast.type === "success" && <CheckCircle2 className="w-4 h-4 text-emerald-200 shrink-0" />}
              {toast.type === "error" && <XCircle className="w-4 h-4 text-rose-200 shrink-0" />}
              {toast.type === "info" && <Sparkles className="w-4 h-4 text-cyan-300 shrink-0" />}
              <span className="text-white font-medium break-words">{toast.text}</span>
              {toast.type === "error" && toast.text.includes("SSH_HOST_KEY_CHANGED") && (
                <button
                  type="button"
                  onClick={() => void handleResetVpsHostKey()}
                  className="ml-1 px-2 py-1 rounded-lg bg-white/20 hover:bg-white/30 text-[10.5px] font-bold text-white whitespace-nowrap shrink-0 cursor-pointer"
                >
                  Сбросить отпечаток
                </button>
              )}
            </div>
            <button
              type="button"
              onClick={dismissToast}
              className="text-white/70 hover:text-white transition p-0.5 shrink-0 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}

        {/* Persistent New Update Notification Banner */}
        {updateInfo?.has_update &&
          !installingUpdate &&
          dismissedUpdateBannerVer !== updateInfo.latest_version && (
            <div
              className={`mx-3.5 mt-1 mb-0.5 px-3 py-2 rounded-xl flex items-center justify-between gap-2 shrink-0 select-none ${
                isLightTheme
                  ? "bg-amber-500/15 text-amber-900"
                  : "bg-amber-500/12 text-amber-100"
              }`}
            >
              <button
                type="button"
                onClick={() => setActiveTab("about")}
                className="flex items-center gap-2 min-w-0 text-left cursor-pointer group"
                title="Открыть описание обновления в разделе «О программе»"
              >
                <Sparkles
                  className={`w-4 h-4 shrink-0 ${
                    isLightTheme ? "text-amber-600" : "text-amber-400"
                  }`}
                />
                <div className="min-w-0">
                  <div className="text-[11.5px] font-bold leading-tight truncate group-hover:underline">
                    Доступно обновление v{updateInfo.latest_version}
                  </div>
                  <div
                    className={`text-[10px] truncate ${
                      isLightTheme ? "text-amber-800/80" : "text-amber-200/75"
                    }`}
                  >
                    Нажмите «Обновить» для установки новой версии
                  </div>
                </div>
              </button>

              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => void handleInstallUpdate()}
                  className="px-2.5 py-1 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-[11px] font-bold text-white transition flex items-center gap-1 cursor-pointer keep-white"
                >
                  <Download className="w-3 h-3 shrink-0" />
                  <span>Обновить</span>
                </button>
                <button
                  type="button"
                  onClick={() => setDismissedUpdateBannerVer(updateInfo.latest_version)}
                  className={`p-1 rounded-lg transition cursor-pointer ${
                    isLightTheme
                      ? "text-amber-800/70 hover:text-amber-950 hover:bg-amber-500/20"
                      : "text-amber-200/60 hover:text-white hover:bg-white/10"
                  }`}
                  title="Скрыть уведомление"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          )}

        {/* ========================================================================= */}
        {/* MAIN PAGE (ПОДКЛЮЧЕНИЕ): EMPTY STATE (LOGO + TITLE) OR CONNECTION VIEW    */}
        {/* ========================================================================= */}
        {activeTab === "dashboard" && (
          !hasTunnelsOrVps ? (
          <div key="tab-dashboard-empty" className="flex-1 flex flex-col items-center justify-center p-6 text-center select-none relative overflow-hidden animate-tab-enter">
            {/* Subtle background glow behind the logo */}
            <div className="w-56 h-56 rounded-full bg-cyan-500/10 blur-3xl absolute pointer-events-none" />

            <div className="relative z-10 flex flex-col items-center max-w-[300px]">
              <div className="w-28 h-28 rounded-3xl overflow-hidden bg-[#0d1424] border-2 border-cyan-500/40 p-2.5 shadow-2xl shadow-cyan-500/15 mb-5 flex items-center justify-center">
                <img
                  src={appIconLogo}
                  alt="NeuroVeil VPN"
                  className="w-full h-full object-contain rounded-2xl pointer-events-none"
                />
              </div>

              <h1 className="text-2xl font-extrabold tracking-tight text-white">
                NeuroVeil VPN
              </h1>
              {!isMobilePlatform && (
                <div className="mt-1.5 inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-cyan-500/15 border border-cyan-500/30 text-[11px] font-mono font-bold text-cyan-300">
                  <span>Версия {APP_VERSION}</span>
                </div>
              )}

              <p className="text-xs text-slate-400 mt-4 leading-relaxed">
                Нет добавленных туннелей или VPS. Добавьте готовый файл конфигурации, ключ или разверните свой сервер в разделе <b className="text-slate-200">«Добавление и Автодеплой»</b>.
              </p>

              <button
                type="button"
                onClick={() => setActiveTab("vps")}
                className="mt-6 w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 text-xs font-bold text-white shadow-lg shadow-cyan-500/20 flex items-center justify-center gap-2 transition cursor-pointer keep-white"
              >
                <Plus className="w-4 h-4" />
                <span>Добавить туннель или VPS</span>
              </button>
            </div>
          </div>
        ) : (
          <div
            key="tab-dashboard"
            className={
              isMobilePlatform
                ? "flex-1 flex flex-col p-3 gap-2.5 overflow-y-auto mobile-scroll-touch min-h-0 animate-tab-enter"
                : "flex-1 flex flex-col p-3.5 gap-3 overflow-hidden h-full min-h-0 animate-tab-enter"
            }
          >
          {/* Missing Core Warning Banner (desktop only, after initial status check) */}
          {!isMobilePlatform &&
            !/Android/i.test(navigator.userAgent || "") &&
            status.singbox_version !== "Проверка..." &&
            !status.singbox_installed && (
            <div className="p-2.5 rounded-xl bg-amber-500/15 border border-amber-500/40 flex items-center justify-between gap-2 shrink-0">
              <div className="flex items-center gap-2 min-w-0">
                <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
                <span className="text-[11px] font-semibold text-amber-200 truncate">
                  Требуется ядро sing-box.exe
                </span>
              </div>
              <button
                onClick={handleDownloadCore}
                disabled={downloadingCore}
                className="px-2.5 py-1 rounded-lg bg-amber-500 hover:bg-amber-400 disabled:opacity-50 text-slate-950 font-bold text-[11px] shrink-0 transition flex items-center gap-1 cursor-pointer"
              >
                <Download className="w-3 h-3" />
                {downloadingCore ? "..." : "Скачать"}
              </button>
            </div>
          )}

          {/* Android Battery Optimization Warning Banner */}
          {isMobilePlatform && !batteryOptIgnored && !batteryBannerDismissed && (
            <div className="p-2.5 rounded-xl bg-amber-500/12 border border-amber-500/40 flex items-center justify-between gap-2 shrink-0">
              <div className="flex items-center gap-2 min-w-0">
                <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
                <span className="text-[10.5px] font-semibold text-amber-200 leading-tight">
                  Ограничение батареи может отключать VPN в фоне
                </span>
              </div>
              <div className="flex items-center gap-1 shrink-0">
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
                  className="px-2.5 py-1 rounded-lg bg-amber-500 hover:bg-amber-400 text-slate-950 font-bold text-[10.5px] transition cursor-pointer"
                >
                  Разрешить
                </button>
                <button
                  type="button"
                  onClick={() => setBatteryBannerDismissed(true)}
                  className="p-1 rounded-lg text-amber-300/70 hover:text-amber-100 hover:bg-amber-500/20 transition cursor-pointer"
                  title="Скрыть"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          )}

          {/* 1. POWER / CONNECT BUTTON CARD */}
          <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800/90 soft-edge-block space-y-2 shrink-0 shadow-md">
            {(() => {
              const powerProfile =
                ((status.connected || status.is_connecting) && status.active_profile_id
                  ? allSelectableProfiles.find((p) => p.id === status.active_profile_id)
                  : null) || selectedProfile;
              const powerProtoMeta = powerProfile
                ? getProtocolMeta(powerProfile.protocol, powerProfile.awg_version)
                : null;
              const powerTheme = powerProtoMeta ? getProtocolPowerTheme(powerProtoMeta) : null;
              const isConnectingBg = !status.connected && Boolean(status.is_connecting);
              const effectiveConnecting = connecting || isConnectingBg;
              const isHandshaking = status.connected && Boolean(status.is_handshaking);
              const isWarmStage =
                isHandshaking ||
                isConnectingBg ||
                (connecting && !status.connected && !reconnectCooldown);

              const buttonStyle: React.CSSProperties | undefined = isWarmStage
                ? undefined
                : powerTheme
                ? status.connected
                  ? {
                      background: powerTheme.connectedBg,
                      borderColor: powerTheme.connectedBorder,
                      boxShadow: powerTheme.connectedGlow,
                    }
                  : {
                      background: powerTheme.idleBg,
                      borderColor: powerTheme.idleBorder,
                      boxShadow: powerTheme.idleGlow,
                    }
                : undefined;

              const iconBoxStyle: React.CSSProperties | undefined = isWarmStage
                ? undefined
                : powerTheme
                ? status.connected
                  ? { background: powerTheme.connectedIconBg }
                  : {
                      background: powerTheme.idleIconBg,
                      border: `1px solid ${powerProtoMeta?.border || "rgba(255,255,255,0.2)"}`,
                    }
                : undefined;

              const dotStyle: React.CSSProperties | undefined = isWarmStage
                ? undefined
                : powerTheme
                ? status.connected
                  ? {
                      backgroundColor: powerTheme.dotColor,
                      boxShadow: `0 0 8px ${powerProtoMeta?.accent || powerTheme.dotColor}`,
                    }
                  : {
                      backgroundColor: powerProtoMeta?.accent || powerTheme.dotColor,
                      boxShadow: `0 0 6px ${powerProtoMeta?.accent || powerTheme.dotColor}`,
                    }
                : undefined;

              return (
                <div data-tour="connect-btn" className="flex items-stretch gap-2">
                <button
                  onClick={handleToggleConnect}
                  disabled={disconnecting || reconnectCooldown}
                  style={buttonStyle}
                  className={`flex-1 min-w-0 pt-3 pb-4 px-3.5 rounded-xl flex items-center justify-between gap-2 transition-all duration-300 cursor-pointer relative overflow-hidden group shadow-lg keep-white hover:brightness-110 ${
                    isWarmStage
                      ? "bg-gradient-to-r from-amber-600 via-orange-600 to-amber-700 text-white shadow-amber-500/25"
                      : !powerTheme
                      ? status.connected
                        ? "bg-gradient-to-r from-emerald-600 via-teal-600 to-emerald-700 text-white shadow-emerald-500/25"
                        : "bg-gradient-to-r from-slate-800 via-[#161f33] to-slate-800 text-white"
                      : "text-white"
                  }`}
                >
                  {(status.connected || isWarmStage) && (
                    <div
                      style={
                        !isWarmStage && powerTheme
                          ? { background: powerTheme.pulseOverlay }
                          : undefined
                      }
                      className={`absolute inset-0 ${
                        isWarmStage
                          ? "bg-amber-400/15 animate-pulse"
                          : !powerTheme
                          ? "bg-emerald-400/10"
                          : ""
                      } pointer-events-none`}
                    />
                  )}

                  <div className="flex items-center gap-2.5 relative z-10 min-w-0">
                    <div
                      style={iconBoxStyle}
                      className={`w-11 h-11 rounded-2xl flex items-center justify-center shrink-0 transition-transform group-hover:scale-105 shadow-inner text-white ${
                        isWarmStage
                          ? "bg-amber-500 shadow-amber-700/50"
                          : !powerTheme
                          ? status.connected
                            ? "bg-emerald-500 shadow-emerald-700/50"
                            : "bg-slate-700/80"
                          : ""
                      }`}
                    >
                      {disconnecting || effectiveConnecting ? (
                        <RefreshCw className="w-6 h-6 animate-spin text-white" />
                      ) : status.connected ? (
                        isHandshaking ? (
                          <Activity className="w-6 h-6 animate-pulse text-amber-100" />
                        ) : (
                          <img
                            src={nvConnectLogo}
                            alt="NV"
                            className="w-7 h-auto object-contain pointer-events-none select-none drop-shadow-[0_1px_4px_rgba(0,0,0,0.28)]"
                          />
                        )
                      ) : (
                        <Power className="w-6 h-6" />
                      )}
                    </div>

                    <div className="text-left min-w-0">
                      <div className="text-[10.5px] font-semibold uppercase tracking-wider text-white/80 group-hover:text-white truncate">
                        {disconnecting
                          ? "Остановка..."
                          : effectiveConnecting
                          ? "Запуск... Нажмите для отмены"
                          : reconnectCooldown
                          ? "Защитная пауза WireGuard"
                          : status.connected
                          ? status.is_handshaking
                            ? "Рукопожатие..."
                            : status.active_profile_name || "Туннель активен"
                          : selectedProfile
                          ? selectedProfile.name
                          : "Ключ не выбран"}
                      </div>
                      <div className="text-[17px] font-extrabold tracking-wide text-white leading-tight truncate mt-0.5">
                        {disconnecting
                          ? "ОТКЛЮЧЕНИЕ..."
                          : effectiveConnecting
                          ? "ОТМЕНИТЬ"
                          : reconnectCooldown
                          ? "ПАУЗА..."
                          : status.connected
                          ? "ОТКЛЮЧИТЬ"
                          : "ПОДКЛЮЧИТЬ"}
                      </div>
                    </div>
                  </div>

                  <div className="shrink-0 self-start pt-0.5 relative z-10">
                    <span
                      style={dotStyle}
                      className={`block w-2.5 h-2.5 rounded-full ${
                        isWarmStage
                          ? "bg-amber-300 animate-ping"
                          : !powerTheme
                          ? status.connected
                            ? "bg-emerald-300 shadow-[0_0_8px_#34d399]"
                            : "bg-slate-500"
                          : ""
                      }`}
                    />
                  </div>

                  {powerProfile && (
                    <span
                      className="absolute bottom-0 right-3 z-10 text-[8.5px] font-mono font-semibold px-2 py-[1.5px] rounded-t-md bg-black/30 text-white/90 leading-tight whitespace-nowrap pointer-events-none"
                      title={
                        isMobilePlatform || routing.mode === "tun"
                          ? "Режим сети: TUN (весь ПК)"
                          : routing.mode === "winpkfilter"
                          ? "Режим сети: WinpkFilter (по приложениям)"
                          : "Режим сети: System Proxy"
                      }
                    >
                      {isMobilePlatform || routing.mode === "tun"
                        ? "TUN"
                        : routing.mode === "winpkfilter"
                        ? "WinpkFilter"
                        : "Proxy"}
                    </span>
                  )}
                </button>
                </div>
              );
            })()}

            {/* External / Third-Party VPN Conflict Warning Banner */}
            {!isMobilePlatform &&
              externalVpn?.detected && (() => {
                const sig = `${externalVpn.clients.join(",")}|${externalVpn.adapters.join(",")}|${externalVpn.proxy_ports.join(",")}`;
                if (dismissedExternalVpnSig === sig) return null;
                return (
                  <div
                    className={`px-3 py-2 rounded-xl border text-[11px] flex items-start justify-between gap-2 ${
                      isLightTheme
                        ? "bg-amber-500/12 border-amber-500/40 text-amber-950"
                        : "bg-amber-950/35 border-amber-500/40 text-amber-100"
                    }`}
                  >
                    <div className="flex items-start gap-2 min-w-0">
                      <AlertTriangle className={`w-4 h-4 shrink-0 mt-0.5 ${isLightTheme ? "text-amber-600" : "text-amber-400"}`} />
                      <div className="min-w-0 space-y-0.5">
                        <div className="font-bold leading-snug">
                          Обнаружен сторонний VPN
                          {externalVpn.clients.length > 0 ? `: ${externalVpn.clients.join(", ")}` : ""}
                        </div>
                        <div className={`text-[10px] leading-snug ${isLightTheme ? "text-amber-900/85" : "text-amber-200/85"}`}>
                          {externalVpn.adapters.length > 0 && (
                            <span className="mr-1.5">Адаптер: <code className="font-mono">{externalVpn.adapters.join(", ")}</code></span>
                          )}
                          {externalVpn.proxy_ports.length > 0 && (
                            <span>Прокси: <code className="font-mono">{externalVpn.proxy_ports.map((p) => `:${p}`).join(", ")}</code></span>
                          )}
                          {externalVpn.adapters.length === 0 && externalVpn.proxy_ports.length === 0 && (
                            <span>Возможен конфликт маршрутов и TUN-адаптера — отключите его перед подключением.</span>
                          )}
                        </div>
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        disabled={externalVpnBusy}
                        onClick={async () => {
                          setExternalVpnBusy(true);
                          try {
                            const res = await invoke<KillExternalVpnResult>("kill_external_vpn_clients");
                            setExternalVpn(res.remaining);
                            if (res.killed.length > 0) {
                              showNotice(
                                "success",
                                `Завершены сторонние клиенты: ${res.killed.join(", ")}`
                              );
                            } else if (res.failed.length > 0) {
                              showNotice(
                                "error",
                                `Не удалось завершить (${res.failed.join(", ")}) — запустите от имени администратора`
                              );
                            } else if (!res.remaining.detected) {
                              showNotice("success", "Сторонние VPN-клиенты не обнаружены");
                            } else {
                              showNotice(
                                "info",
                                "Процессы не найдены — отключите сторонний VPN-адаптер или прокси вручную"
                              );
                            }
                          } catch (err: any) {
                            showNotice("error", String(err));
                          } finally {
                            setExternalVpnBusy(false);
                          }
                        }}
                        className={`px-2 py-1 rounded-lg text-[10px] font-bold transition cursor-pointer disabled:opacity-50 ${
                          isLightTheme
                            ? "bg-rose-500/18 hover:bg-rose-500/28 text-rose-800"
                            : "bg-rose-500/20 hover:bg-rose-500/32 text-rose-200"
                        }`}
                        title="Принудительно завершить сторонние VPN-клиенты и их службы"
                      >
                        Закрыть
                      </button>
                      <button
                        type="button"
                        disabled={externalVpnBusy}
                        onClick={async () => {
                          setExternalVpnBusy(true);
                          try {
                            const rep = await invoke<ExternalVpnReport>("detect_external_vpn");
                            setExternalVpn(rep);
                            if (!rep.detected) {
                              showNotice("success", "Сторонние VPN-клиенты не обнаружены");
                            }
                          } catch {} finally {
                            setExternalVpnBusy(false);
                          }
                        }}
                        className={`p-1 rounded-lg transition cursor-pointer disabled:opacity-50 ${
                          isLightTheme ? "hover:bg-amber-500/20 text-amber-800" : "hover:bg-amber-500/20 text-amber-300"
                        }`}
                        title="Перепроверить сторонние VPN"
                      >
                        <RefreshCw className={`w-3.5 h-3.5 ${externalVpnBusy ? "animate-spin" : ""}`} />
                      </button>
                      <button
                        type="button"
                        onClick={() => setDismissedExternalVpnSig(sig)}
                        className={`p-1 rounded-lg transition cursor-pointer ${
                          isLightTheme ? "hover:bg-amber-500/20 text-amber-800" : "hover:bg-amber-500/20 text-amber-300"
                        }`}
                        title="Скрыть предупреждение"
                      >
                        <X className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })()}

            {/* Live Hydra v2 Telemetry Pill */}
            {(status.connected || Boolean(status.is_connecting) || connecting) &&
              status.enigma_rotor_info && (
                <div className="px-3 py-1.5 rounded-xl bg-sky-500/[0.10] flex items-center justify-between gap-2 text-[10.5px] font-mono text-sky-200">
                  <span className="flex items-center gap-2 min-w-0">
                    <span className="w-2 h-2 rounded-full bg-sky-400 shadow-[0_0_8px_#38bdf8] shrink-0" />
                    <span className="truncate">{status.enigma_rotor_info}</span>
                  </span>
                  <span className="text-[9px] px-1.5 py-0.5 rounded-md bg-sky-500/20 text-sky-300 font-bold shrink-0">
                    HYDRA
                  </span>
                </div>
              )}

            {/* Live Veil / Obscure Transport Telemetry Pill */}
            {(status.connected || Boolean(status.is_connecting) || connecting) &&
              status.veil_transport_info && (() => {
                const isObscureActive = (status.active_protocol || "").toLowerCase() === "obscure";
                return (
                  <div
                    className={`px-3 py-1.5 rounded-xl flex items-center justify-between gap-2 text-[10.5px] font-mono ${
                      isObscureActive
                        ? "bg-purple-500/[0.10] text-purple-200"
                        : "bg-emerald-500/[0.10] text-emerald-200"
                    }`}
                  >
                    <span className="flex items-center gap-2 min-w-0">
                      <span
                        className={`w-2 h-2 rounded-full shrink-0 ${
                          isObscureActive
                            ? "bg-purple-400 shadow-[0_0_8px_#a855f7]"
                            : "bg-emerald-400 shadow-[0_0_8px_#10b981]"
                        }`}
                      />
                      <span className="truncate">{status.veil_transport_info}</span>
                    </span>
                    <span
                      className={`text-[9px] px-1.5 py-0.5 rounded-md font-bold shrink-0 ${
                        isObscureActive
                          ? "bg-purple-500/20 text-purple-300"
                          : "bg-emerald-500/20 text-emerald-300"
                      }`}
                    >
                      {isObscureActive ? "OBSCURE" : "VEIL"}
                    </span>
                  </div>
                );
              })()}

            {/* Unified Borderless Metrics Strip (isolated component — traffic ticks repaint only these 3 numbers) */}
            <TrafficStatsStrip
              isLightTheme={isLightTheme}
              selectedProfileId={selectedProfile?.id ?? null}
              selectedProfileBaseTotalBytes={
                (selectedProfile?.total_down_bytes || 0) + (selectedProfile?.total_up_bytes || 0)
              }
              formatBytes={formatBytes}
              onOpenLogs={handleOpenLogsPopup}
            />
          </div>

          {/* 3. QUICK PRESET BAR (Предустановки) */}
          <div
            data-tour="presets-bar"
            className="p-2.5 rounded-2xl bg-[#111827] border border-slate-800/90 soft-edge-block space-y-2 shrink-0"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="text-[11px] font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5">
                <Bookmark className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                <span>Предустановки маршрутизации</span>
              </div>
              {status.connected && (
                <span
                  className={`text-[9px] px-1.5 py-0.5 rounded-full font-semibold shrink-0 ${
                    isLightTheme
                      ? "bg-emerald-600/15 text-emerald-700"
                      : "bg-emerald-500/15 text-emerald-300"
                  }`}
                >
                  ⚡ На лету
                </span>
              )}
            </div>

            {/* Horizontal scrollable quick routing preset chips */}
            {routingPresets.length > 0 ? (
              <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5 custom-scrollbar">
                {routingPresets.map((pr) => {
                  const isActive = activePresetId === pr.id;
                  return (
                    <button
                      key={pr.id}
                      type="button"
                      disabled={isApplyingPreset}
                      onClick={() => void handleSelectPreset(pr)}
                      className={`nv-preset-chip px-2.5 py-1 rounded-lg text-[11px] font-medium cursor-pointer shrink-0 flex items-center gap-1.5 disabled:opacity-50 disabled:cursor-wait ${
                        isActive ? "is-active font-semibold" : ""
                      }`}
                    >
                      <span
                        style={
                          isActive
                            ? {
                                backgroundColor: "var(--color-accent)",
                                boxShadow: "0 0 6px var(--color-accent-glow)",
                              }
                            : undefined
                        }
                        className={`w-1.5 h-1.5 rounded-full ${
                          isActive ? "" : isLightTheme ? "bg-slate-400" : "bg-slate-600"
                        }`}
                      />
                      <span>{pr.name}</span>
                    </button>
                  );
                })}
              </div>
            ) : (
              <div className="text-[11px] text-slate-500">
                Нет сохранённых предустановок
              </div>
            )}
          </div>

          {/* 4. ADDED TUNNELS LIST (Добавленные туннели) */}
          <div
            data-tour="keys-list"
            className={`flex-1 flex flex-col p-3 rounded-2xl bg-[#111827] border border-slate-800/90 soft-edge-block overflow-hidden ${
              isMobilePlatform ? "min-h-[220px]" : "min-h-0"
            }`}
          >
            <div className="flex items-center justify-between gap-2 pb-2 mb-2 border-b border-white/[0.06] shrink-0">
              <span className="text-[11px] font-bold uppercase tracking-wider text-slate-300 flex items-center gap-1.5 truncate min-w-0">
                <Layers className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                <span className="truncate">Ключи ({totalVisibleTunnelCount})</span>
              </span>
              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => setActiveTab("vps")}
                  className="nv-tonal-btn px-2.5 py-1 rounded-lg text-[11px] font-semibold text-cyan-300 cursor-pointer flex items-center gap-1 whitespace-nowrap"
                  title="Добавить конфиг, ссылку или развернуть VPS"
                >
                  <Plus className="w-3 h-3 text-cyan-400 shrink-0" />
                  <span>Добавить</span>
                </button>
                <button
                  type="button"
                  onClick={() => setActiveTab("profiles")}
                  className="nv-tonal-btn px-2.5 py-1 rounded-lg text-[11px] font-semibold text-slate-200 cursor-pointer flex items-center gap-1 whitespace-nowrap"
                  title="Настройка конфигураций и устройств"
                >
                  <Sliders className="w-3 h-3 text-slate-400 shrink-0" />
                  <span>Настроить</span>
                </button>
              </div>
            </div>

            {totalVisibleTunnelCount === 0 ? (
              <div className="flex-1 flex flex-col items-center justify-center p-4 rounded-xl bg-[#0b101d] border border-dashed border-slate-700 text-center space-y-2.5">
                <p className="text-xs text-slate-400">
                  {isMobilePlatform
                    ? "Нет добавленных туннелей на этом устройстве. Импортируйте файл/ключ или разверните свой VPS."
                    : "Нет добавленных туннелей на этом ПК. Импортируйте файл/ключ или разверните свой VPS."}
                </p>
                <button
                  onClick={() => setActiveTab("vps")}
                  className="px-3 py-1.5 rounded-lg bg-cyan-600 hover:bg-cyan-500 text-xs font-semibold text-white transition cursor-pointer"
                >
                  Добавление и Автодеплой
                </button>
              </div>
            ) : (
              <div className="flex-1 overflow-y-auto space-y-1.5 pr-1 custom-scrollbar min-h-0">
                {visibleDashboardProfiles.map((p) => {
                  const isCurrentSelected =
                    p.id === (status.active_profile_id || selectedProfileId);
                  const isLiveConnected =
                    status.connected &&
                    status.active_profile_id === p.id;
                  const isLiveActive =
                    (status.connected || Boolean(status.is_connecting)) &&
                    status.active_profile_id === p.id;
                  const shownListenPort =
                    isLiveActive && status.active_listen_port
                      ? status.active_listen_port
                      : p.listen_port;
                  const shownServerPort =
                    isLiveActive && status.active_port ? status.active_port : p.port;
                  const isPrem = Boolean(p.is_premium);
                  const protoMeta = getProtocolMeta(p.protocol, p.awg_version);
                  const lightProto = LIGHT_PROTOCOL_COLORS[protoMeta.id];
                  const selectedBorderColor = isLightTheme
                    ? lightProto?.border || protoMeta.accent
                    : protoMeta.accent;
                  const selectedBg = isLightTheme
                    ? lightProto?.bg || protoMeta.bg
                    : protoMeta.gradient || protoMeta.bg;

                  return (
                    <div
                      key={p.id}
                      onClick={() => handleQuickSwitchProfile(p.id)}
                      style={
                        !isPrem && isCurrentSelected
                          ? {
                              borderColor: selectedBorderColor,
                              background: selectedBg,
                              boxShadow: isLightTheme
                                ? `inset 0 0 12px ${protoMeta.accent}22`
                                : `inset 0 0 16px ${protoMeta.accent}30`,
                            }
                          : undefined
                      }
                      className={`relative overflow-hidden px-2.5 py-2 rounded-xl cursor-pointer transition flex items-center justify-between gap-2 group ${
                        isPrem
                          ? isCurrentSelected
                            ? "nv-tile-selected"
                            : "nv-tile-premium"
                          : isCurrentSelected
                          ? "border hover:brightness-110"
                          : "nv-tunnel-row"
                      }`}
                    >
                      {isPrem && isCurrentSelected && (
                        <span
                          aria-hidden="true"
                          className={`pointer-events-none absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-r-full ${
                            isLightTheme
                              ? "bg-gradient-to-b from-amber-400 via-amber-500 to-amber-600 shadow-[0_0_8px_rgba(217,119,6,0.55)]"
                              : "bg-gradient-to-b from-yellow-200 via-amber-400 to-amber-600 shadow-[0_0_10px_rgba(251,191,36,0.85)]"
                          }`}
                        />
                      )}
                      {isPrem && (
                        <svg
                          className="absolute top-0 right-0 w-6 h-6 pointer-events-none z-10"
                          viewBox="0 0 24 24"
                          aria-hidden="true"
                        >
                          <defs>
                            <linearGradient id={`nv-gold-dash-${p.id}`} x1="0" y1="0" x2="1" y2="1">
                              <stop offset="0%" stopColor="#fef08a" />
                              <stop offset="45%" stopColor="#f59e0b" />
                              <stop offset="100%" stopColor="#b45309" />
                            </linearGradient>
                          </defs>
                          <polygon points="0,0 24,0 24,24" fill={`url(#nv-gold-dash-${p.id})`} />
                          <line
                            x1="0"
                            y1="0"
                            x2="24"
                            y2="24"
                            stroke="rgba(255,255,255,0.45)"
                            strokeWidth="0.7"
                          />
                        </svg>
                      )}
                      <div className="flex items-center gap-2 min-w-0 flex-1">
                        {renderProtocolBadge(p.protocol, p.awg_version)}

                        <div className="min-w-0 flex-1">
                          <div className="text-xs font-bold text-white flex items-center gap-1.5 truncate">
                            <span className="truncate">{p.name}</span>
                            {isLiveConnected && (
                              <span
                                className={`text-[9px] px-1.5 py-0.2 rounded-full border animate-pulse font-mono font-medium shrink-0 ${
                                  isLightTheme
                                    ? "bg-emerald-600/15 text-emerald-700 border-emerald-600/35"
                                    : "bg-emerald-500/20 text-emerald-300 border-emerald-500/40"
                                }`}
                              >
                                ON
                              </span>
                            )}
                          </div>
                          <div className="text-[10px] text-slate-400 font-mono truncate flex items-center gap-1.5">
                            {isPrem ? (
                              <span className="truncate inline-flex items-center gap-1 text-amber-300/90 font-sans font-semibold">
                                <Lock className="w-2.5 h-2.5 shrink-0" />
                                Премиум • Защищённый конфиг
                              </span>
                            ) : (
                              <>
                                <span className="truncate">
                                  {formatHostPort(p.server, shownServerPort)}
                                </span>
                                {(p.protocol === "amneziawg" ||
                                  p.protocol === "awg_quic" ||
                                  p.protocol === "awg2" ||
                                  isEnigmaKeybookProtocol(p.protocol) ||
                                  p.protocol === "wireguard") &&
                                  shownListenPort && (
                                    <span
                                      className={`text-[9.5px] font-mono shrink-0 ${
                                        isLightTheme ? "text-emerald-700/90" : "text-emerald-400/80"
                                      }`}
                                      title="Локальный порт прослушивания (ListenPort)"
                                    >
                                      • :{shownListenPort}
                                    </span>
                                  )}
                                {isEnigmaKeybookProtocol(p.protocol) &&
                                  !(p.enigma_keybook || p.enigma_key_path)?.trim() && (
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        void handleImportEnigmaKeybook(p.id);
                                      }}
                                      className="text-[9px] px-1.5 py-0.2 rounded border bg-amber-500/15 hover:bg-amber-500/25 border-amber-500/40 text-amber-300 font-semibold shrink-0 cursor-pointer"
                                      title="Нет .nvkey ключ-книги — нажмите, чтобы импортировать"
                                    >
                                      Нет .nvkey
                                    </button>
                                  )}
                              </>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex items-center gap-1.5 shrink-0 pr-2">
                        {p.ping_ms != null ? (
                          <span
                            onClick={(e) => {
                              e.stopPropagation();
                              handlePingProfile(p.id);
                            }}
                            className={`text-[10px] font-mono font-semibold hover:underline ${
                              isLightTheme ? "text-emerald-700" : "text-emerald-400"
                            }`}
                            title="Нажмите для повторного пинга"
                          >
                            {p.ping_ms} мс
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              handlePingProfile(p.id);
                            }}
                            disabled={pingingId === p.id}
                            className="tunnel-ping-btn text-[9px] px-1.5 py-0.5 rounded transition cursor-pointer"
                          >
                            {pingingId === p.id ? "..." : "Пинг"}
                          </button>
                        )}

                        {!isPrem && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              handleOpenEditModal(p);
                            }}
                            className="p-1 rounded-lg text-slate-400 hover:text-cyan-300 hover:bg-slate-800 transition"
                            title="Настроить параметры туннеля"
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </div>
          )
        )}


        {/* TAB 2: ПРЕМИУМ ПОДПИСКА */}
        {activeTab === "premium" && (
          <div key="tab-premium" className="flex-1 flex flex-col min-h-0 overflow-hidden animate-tab-enter">
          <LazyErrorBoundary resetKey={activeTab}>
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
          <PremiumTab
            premium={premiumState}
            status={status}
            routing={routing}
            isLightTheme={isLightTheme}
            isMobilePlatform={isMobilePlatform}
            onScanQr={() => void handleScanQrCode()}
            onPremiumUpdated={(next) => {
              setPremiumState(next);
              if (next.status === "active" && (next.safe_profiles || []).length > 0) {
                const alreadyValidSelection =
                  next.safe_profiles.some((sp) => sp.id === selectedProfileId) ||
                  profiles.some((p) => p.id === selectedProfileId);
                if (!alreadyValidSelection) {
                  const firstId = next.safe_profiles[0].id;
                  setSelectedProfileId(firstId);
                  setRoutingProfileId(firstId);
                  void invoke("select_profile", { profileId: firstId }).catch(() => {});
                }
              } else if (next.status !== "active") {
                const stillRegular = profiles.some((p) => p.id === selectedProfileId);
                if (!stillRegular) {
                  setSelectedProfileId(profiles[0]?.id || "");
                }
              }
            }}
            onStatusUpdated={(next) => applyStatusUpdate(next)}
            onDisconnect={async () => {
              if (!status.connected && !status.is_connecting && !connecting) return;
              await handleToggleConnect();
            }}
            onOpenBuyModal={() => void openPopupWindow("premium_buy")}
            showNotice={showNotice}
          />
          </Suspense>
          </LazyErrorBoundary>
          </div>
        )}

        {/* TAB 4: ДОБАВЛЕНИЕ КОНФИГУРАЦИЙ И АВТОДЕПЛОЙ VPS */}
        {activeTab === "vps" && (
          <div key="tab-vps" className="flex-1 overflow-y-auto p-4 flex flex-col justify-between h-full min-h-0 space-y-3 animate-tab-enter">
            <div className="space-y-3">
              {/* Section Header */}
              <div>
                <h2 className="text-[15px] font-bold text-white flex items-center gap-2 tracking-tight">
                  <Server className="w-4.5 h-4.5 text-cyan-400 shrink-0" />
                  Добавление конфигураций и Автодеплой
                </h2>
                <p className="text-[11px] text-slate-400 mt-0.5 leading-relaxed">
                  Выберите способ добавления туннеля, развертывания или управления сервером.
                </p>
              </div>

              {/* Main Action Buttons — Clean Borderless Surface */}
              <div data-tour="vps-actions" className="p-2.5 rounded-2xl nv-vps-card space-y-1.5">
                {/* 0. Сканировать QR-код (Android) */}
                {isMobilePlatform && (
                  <button
                    type="button"
                    onClick={() => void handleScanQrCode()}
                    className="w-full p-3 rounded-xl nv-key-row flex items-center justify-between gap-3 text-left group cursor-pointer"
                  >
                    <div className="flex items-center gap-3 min-w-0">
                      <div className="w-10 h-10 rounded-xl bg-cyan-500/14 flex items-center justify-center text-cyan-400 group-hover:scale-105 transition shrink-0">
                        <ScanLine className="w-5 h-5" />
                      </div>
                      <div className="min-w-0">
                        <div className="text-[13px] font-bold text-white group-hover:text-cyan-300 transition">
                          Сканировать QR-код
                        </div>
                        <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                          Навести камеру на QR-код с ПК или выбрать скриншот QR из галереи
                        </div>
                      </div>
                    </div>
                    <span
                      className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                        isLightTheme
                          ? "bg-cyan-600/14 text-cyan-700"
                          : "bg-cyan-500/16 text-cyan-300"
                      }`}
                    >
                      Камера
                    </span>
                  </button>
                )}

                {/* 1. Добавить из файла */}
                <button
                  type="button"
                  onClick={handlePickConfigFile}
                  className="w-full p-3 rounded-xl nv-key-row flex items-center justify-between gap-3 text-left group cursor-pointer"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-sky-500/14 flex items-center justify-center text-sky-400 group-hover:scale-105 transition shrink-0">
                      <FolderOpen className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <div className="text-[13px] font-bold text-white group-hover:text-sky-300 transition">
                        Добавить из файла
                      </div>
                      <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                        {isMobilePlatform
                          ? "Выбрать файл конфигурации (.conf, .json, .txt, .nvkey, .zip) на устройстве"
                          : "Выбрать файл конфигурации (.conf, .json, .txt, .nvkey, .zip) в Проводнике Windows"}
                      </div>
                    </div>
                  </div>
                  <span
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                      isLightTheme
                        ? "bg-sky-600/14 text-sky-700"
                        : "bg-sky-500/16 text-sky-300"
                    }`}
                  >
                    Выбрать
                  </span>
                </button>

                {/* 2. Вставить ключ */}
                <button
                  type="button"
                  onClick={() => void openPopupWindow("key")}
                  className="w-full p-3 rounded-xl nv-key-row flex items-center justify-between gap-3 text-left group cursor-pointer"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-violet-500/14 flex items-center justify-center text-violet-400 group-hover:scale-105 transition shrink-0">
                      <Key className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <div className="text-[13px] font-bold text-white group-hover:text-violet-300 transition">
                        Вставить ключ
                      </div>
                      <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                        Вставить ключ-ссылку (veil://, obscure://, hydra://, vless://, awg://, hy2://) или текст конфига
                      </div>
                    </div>
                  </div>
                  <span
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                      isLightTheme
                        ? "bg-violet-600/14 text-violet-700"
                        : "bg-violet-500/16 text-violet-300"
                    }`}
                  >
                    Открыть
                  </span>
                </button>

                {/* 3. Добавить VPS */}
                <button
                  type="button"
                  onClick={() => void openPopupWindow("vps")}
                  className="w-full p-3 rounded-xl nv-key-row flex items-center justify-between gap-3 text-left group cursor-pointer"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-emerald-500/14 flex items-center justify-center text-emerald-400 group-hover:scale-105 transition shrink-0">
                      <Server className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <div className="text-[13px] font-bold text-white group-hover:text-emerald-300 transition">
                        Добавить VPS
                      </div>
                      <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                        Автодеплой нового контейнера на Linux VPS по SSH (без перезаписи старых)
                      </div>
                    </div>
                  </div>
                  <span
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                      isLightTheme
                        ? "bg-emerald-600/14 text-emerald-700"
                        : "bg-emerald-500/16 text-emerald-300"
                    }`}
                  >
                    Открыть
                  </span>
                </button>

                {/* 4. Управление VPS */}
                <button
                  type="button"
                  onClick={() => void openPopupWindow("vps_admin")}
                  className="w-full p-3 rounded-xl nv-key-row flex items-center justify-between gap-3 text-left group cursor-pointer"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-amber-500/14 flex items-center justify-center text-amber-400 group-hover:scale-105 transition shrink-0">
                      <Sliders className="w-5 h-5" />
                    </div>
                    <div className="min-w-0">
                      <div className="text-[13px] font-bold text-white group-hover:text-amber-300 transition">
                        Управление VPS
                      </div>
                      <div className="text-[11px] text-slate-400 mt-0.5 leading-snug">
                        Вход по SSH: управление контейнерами, конфигами и выпуск новых ключей
                      </div>
                    </div>
                  </div>
                  <span
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold shrink-0 ${
                      isLightTheme
                        ? "bg-amber-600/14 text-amber-700"
                        : "bg-amber-500/16 text-amber-300"
                    }`}
                  >
                    Открыть
                  </span>
                </button>
              </div>
            </div>

            {/* Footer status indicator inside section */}
            <div className="px-3.5 py-2.5 rounded-2xl nv-vps-card flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <Layers className="w-4 h-4 text-cyan-400 shrink-0" />
                <span className="text-xs text-slate-300 truncate">
                  Добавлено туннелей: <b className="text-white">{totalVisibleTunnelCount}</b>
                </span>
              </div>
              {totalVisibleTunnelCount > 0 && (
                <button
                  type="button"
                  onClick={() => setActiveTab("dashboard")}
                  className="h-7 px-3 rounded-lg nv-tonal-btn text-[11px] font-semibold text-cyan-300 cursor-pointer shrink-0"
                >
                  Перейти к подключению
                </button>
              )}
            </div>
          </div>
        )}

        {/* TAB 2: НАСТРОЙКА КОНФИГУРАЦИЙ */}
        {activeTab === "profiles" && (
          <div key="tab-profiles" className="flex-1 overflow-y-auto p-3.5 space-y-3.5 animate-tab-enter">
            {/* Header */}
            <div className="flex items-center justify-between">
              <div>
                <h2 className="text-[15px] font-bold text-white flex items-center gap-2 tracking-tight">
                  <Sliders className="w-4 h-4 text-cyan-400" />
                  Настройка конфигураций
                </h2>
                <p className="text-[11px] text-slate-400 mt-0.5">
                  Управление установленными туннелями, редактирование параметров и экспорт (.conf / QR).
                </p>
              </div>
            </div>

            {/* ТУННЕЛИ, УСТАНОВЛЕННЫЕ В ПРИЛОЖЕНИИ */}
            <div className="p-3.5 rounded-2xl nv-vps-card space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2.5 min-w-0">
                  <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center text-cyan-400 shrink-0">
                    <Monitor className="w-4 h-4" />
                  </div>
                  <div className="min-w-0">
                    <h3 className="text-xs font-bold text-white flex items-center gap-2">
                      <span>Установленные туннели</span>
                      <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/16 text-cyan-300 font-semibold font-mono">
                        {visibleClientProfiles.length}
                      </span>
                    </h3>
                    <p className="text-[10.5px] text-slate-400 truncate">
                      Конфигурации для защиты и маршрутизации трафика на этом ПК
                    </p>
                  </div>
                </div>
              </div>

              {/* Client Tunnels List */}
              <div className="space-y-2">
                {visibleClientProfiles.length === 0 ? (
                  <div className="p-5 rounded-xl nv-stats-strip text-center space-y-2">
                    <Monitor className="w-7 h-7 text-slate-500 mx-auto" />
                    <div className="text-xs font-semibold text-slate-300">
                      Нет установленных туннелей в приложении
                    </div>
                    <p className="text-[10.5px] text-slate-400 max-w-xs mx-auto">
                      Добавьте конфигурацию из файла, по ключу или через Автодеплой VPS в соответствующем разделе.
                    </p>
                  </div>
                ) : (
                  <>
                    {visibleClientProfiles.map((prof) => {
                    const isPrem = Boolean(prof.is_premium);
                    const protoMeta = getProtocolMeta(prof.protocol, prof.awg_version);
                    const lightProto = LIGHT_PROTOCOL_COLORS[protoMeta.id];
                    const selectedBorderColor = isLightTheme
                      ? lightProto?.border || protoMeta.accent
                      : protoMeta.accent;
                    const selectedBg = isLightTheme
                      ? lightProto?.bg || protoMeta.bg
                      : protoMeta.gradient || protoMeta.bg;
                    const isSelected = selectedProfileId === prof.id;
                    return (
                    <div
                      key={prof.id}
                      style={
                        !isPrem && isSelected
                          ? {
                              borderColor: selectedBorderColor,
                              background: selectedBg,
                              boxShadow: isLightTheme
                                ? `inset 0 0 12px ${protoMeta.accent}22`
                                : `inset 0 0 14px ${protoMeta.accent}2c`,
                            }
                          : undefined
                      }
                      className={`relative overflow-hidden p-3 rounded-xl flex flex-col gap-2 ${
                        isPrem
                          ? isSelected
                            ? "nv-tile-selected"
                            : "nv-tile-premium"
                          : isSelected
                          ? "border transition"
                          : "nv-key-row"
                      }`}
                    >
                      {isPrem && isSelected && (
                        <span
                          aria-hidden="true"
                          className={`pointer-events-none absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full ${
                            isLightTheme
                              ? "bg-gradient-to-b from-amber-400 via-amber-500 to-amber-600 shadow-[0_0_8px_rgba(217,119,6,0.55)]"
                              : "bg-gradient-to-b from-yellow-200 via-amber-400 to-amber-600 shadow-[0_0_10px_rgba(251,191,36,0.85)]"
                          }`}
                        />
                      )}
                      {isPrem && (
                        <svg
                          className="absolute top-0 right-0 w-7 h-7 pointer-events-none z-10"
                          viewBox="0 0 28 28"
                          aria-hidden="true"
                        >
                          <defs>
                            <linearGradient id={`nv-gold-list-${prof.id}`} x1="0" y1="0" x2="1" y2="1">
                              <stop offset="0%" stopColor="#fef08a" />
                              <stop offset="45%" stopColor="#f59e0b" />
                              <stop offset="100%" stopColor="#b45309" />
                            </linearGradient>
                          </defs>
                          <polygon points="0,0 28,0 28,28" fill={`url(#nv-gold-list-${prof.id})`} />
                          <line
                            x1="0"
                            y1="0"
                            x2="28"
                            y2="28"
                            stroke="rgba(255,255,255,0.45)"
                            strokeWidth="0.7"
                          />
                        </svg>
                      )}
                      {/* Row 1: Protocol Badge + Full Name */}
                      <div className="flex items-center gap-2 min-w-0 pr-4">
                        <div className="flex items-center gap-2 min-w-0 flex-1">
                          {renderProtocolBadge(prof.protocol, prof.awg_version)}
                          {prof.multi_group_id && (
                            <span
                              className="text-[9.5px] px-1.5 py-0.5 rounded-md bg-indigo-500/18 text-indigo-300 font-bold inline-flex items-center gap-1 shrink-0 max-w-[120px]"
                              title={`Мульти-протокол: ${prof.multi_group_name || "Пакет"}`}
                            >
                              <Layers className="w-2.5 h-2.5 shrink-0" />
                              <span className="truncate">
                                {prof.multi_group_name || "МУЛЬТИ"}
                              </span>
                            </span>
                          )}
                          <span
                            className="text-[12.5px] font-bold text-white truncate min-w-0 flex-1"
                            title={prof.name}
                          >
                            {prof.name}
                          </span>
                        </div>
                      </div>

                      {/* Missing Private Key Warning (if applicable) */}
                      {!isPrem && (prof.protocol === "amneziawg" ||
                        prof.protocol === "awg_quic" ||
                        prof.protocol === "awg_vless" ||
                        prof.protocol === "awg2" ||
                        isEnigmaKeybookProtocol(prof.protocol) ||
                        prof.protocol === "wireguard") &&
                        !(prof.awg_private_key || prof.password)?.trim() && (
                          <div className="flex items-center">
                            <span
                              onClick={(e) => {
                                e.stopPropagation();
                                handleOpenEditModal(prof);
                              }}
                              className={`text-[10px] px-2 py-0.5 rounded-md font-medium inline-flex items-center gap-1 cursor-pointer hover:bg-amber-500/25 ${
                                isLightTheme
                                  ? "bg-amber-500/16 text-amber-800"
                                  : "bg-amber-500/16 text-amber-300"
                              }`}
                              title="Нажмите для ввода ключа"
                            >
                              <AlertTriangle
                                className={`w-3 h-3 shrink-0 ${
                                  isLightTheme ? "text-amber-600" : "text-amber-400"
                                }`}
                              />
                              Нет Private Key — нажмите, чтобы указать
                            </span>
                          </div>
                        )}

                      {/* Missing .nvkey Keybook Warning for Enigma / Hydra */}
                      {!isPrem && isEnigmaKeybookProtocol(prof.protocol) &&
                        !(prof.enigma_keybook || prof.enigma_key_path)?.trim() && (
                          <div className="flex items-center">
                            <span
                              onClick={(e) => {
                                e.stopPropagation();
                                void handleImportEnigmaKeybook(prof.id);
                              }}
                              className={`text-[10px] px-2 py-0.5 rounded-md font-medium inline-flex items-center gap-1 cursor-pointer hover:bg-amber-500/25 ${
                                isLightTheme
                                  ? "bg-amber-500/16 text-amber-800"
                                  : "bg-amber-500/16 text-amber-300"
                              }`}
                              title="Нажмите, чтобы импортировать .nvkey или .zip ключ-книгу"
                            >
                              <AlertTriangle
                                className={`w-3 h-3 shrink-0 ${
                                  isLightTheme ? "text-amber-600" : "text-amber-400"
                                }`}
                              />
                              Нет .nvkey — нажмите, чтобы импортировать
                            </span>
                          </div>
                        )}

                      {/* Row 2: Server Endpoint & Ports */}
                      <div className="flex items-center gap-1.5 flex-wrap text-[10.5px] font-mono">
                        {isPrem ? (
                          <span className="px-2 py-0.5 rounded-md bg-amber-500/14 text-amber-200 font-sans font-semibold inline-flex items-center gap-1">
                            <Crown className="w-3 h-3 text-amber-400" />
                            <span>Премиум-подписка • Конфиг защищён</span>
                          </span>
                        ) : (
                          <>
                            <span className="tunnel-meta-chip font-semibold px-2 py-0.5 rounded-md truncate max-w-[195px]">
                              {formatHostPort(prof.server, prof.port)}
                            </span>
                            {prof.listen_port && (
                              <span className="tunnel-meta-chip px-1.5 py-0.5 rounded-md shrink-0">
                                :{prof.listen_port}
                              </span>
                            )}
                            {(prof.awg_hop_ports || prof.hop_ports) && (
                              <span
                                className="tunnel-hop-chip px-1.5 py-0.5 rounded-md truncate max-w-[130px]"
                                title={`Hop: ${prof.awg_hop_ports || prof.hop_ports}`}
                              >
                                Hop: {prof.awg_hop_ports || prof.hop_ports}
                              </span>
                            )}
                          </>
                        )}
                      </div>

                      {/* Row 3: Action Toolbar (single clean borderless row) */}
                      <div className="flex items-center justify-between gap-1.5 pt-1 flex-nowrap">
                        <button
                          onClick={async () => {
                            if (!isPrem && prof.pinned_on_pc === false) {
                              await handlePinProfileOnPc(prof.id);
                            }
                            await handleQuickSwitchProfile(prof.id);
                            if (
                              !isPrem &&
                              (prof.protocol === "amneziawg" ||
                                prof.protocol === "awg_quic" ||
                                prof.protocol === "awg_vless" ||
                                prof.protocol === "awg2" ||
                                isEnigmaKeybookProtocol(prof.protocol) ||
                                prof.protocol === "wireguard") &&
                              !(prof.awg_private_key || prof.password)?.trim()
                            ) {
                              showNotice(
                                "info",
                                "Внимание: в профиле не указан приватный ключ (Private Key). Введите ключ в настройках (✏️) или выберите .conf / .nvkey файл."
                              );
                            } else if (
                              !isPrem &&
                              isEnigmaKeybookProtocol(prof.protocol) &&
                              !(prof.enigma_keybook || prof.enigma_key_path)?.trim()
                            ) {
                              showNotice(
                                "info",
                                "Внимание: в профиле Hydra v2 отсутствует файл-книга .nvkey. Импортируйте .nvkey в настройках (✏️)."
                              );
                            }
                            setActiveTab("dashboard");
                          }}
                          className={`h-7 px-2.5 rounded-lg text-[10.5px] font-semibold transition shrink-0 whitespace-nowrap cursor-pointer ${
                            isSelected
                              ? "bg-emerald-600 text-white shadow-sm shadow-emerald-600/25 keep-white"
                              : "nv-tonal-btn text-slate-200"
                          }`}
                        >
                          {isSelected
                            ? isMobilePlatform
                              ? "Выбран"
                              : "Выбран на ПК"
                            : isMobilePlatform
                            ? "Выбрать"
                            : "Выбрать на ПК"}
                        </button>

                        {isPrem ? (
                          <button
                            type="button"
                            onClick={() => setActiveTab("premium")}
                            className="h-7 px-2.5 rounded-lg bg-amber-500/14 hover:bg-amber-500/24 text-[10.5px] font-semibold text-amber-200 flex items-center gap-1 cursor-pointer transition shrink-0"
                            title="Управление премиум-подпиской"
                          >
                            <Crown className="w-3 h-3 text-amber-400" />
                            <span>Подписка</span>
                          </button>
                        ) : (
                        <div className="flex items-center gap-0.5 flex-nowrap justify-end shrink-0">
                          <button
                            onClick={() => handleOpenQrModal(prof)}
                            className="w-7 h-7 rounded-lg nv-icon-ghost text-purple-300 flex items-center justify-center shrink-0 cursor-pointer"
                            title="Показать QR-код для телефона"
                          >
                            <QrCode className="w-3.5 h-3.5" />
                          </button>

                          <button
                            onClick={() => {
                              if (isEnigmaKeybookProtocol(prof.protocol)) {
                                void handleExportEnigmaKeybook(prof);
                              } else if (
                                prof.protocol === "amneziawg" ||
                                prof.protocol === "awg_quic" ||
                                prof.protocol === "awg_vless" ||
                                prof.protocol === "awg2" ||
                                prof.protocol === "wireguard"
                              ) {
                                handleDownloadAwgConf(prof);
                              } else {
                                handleExportJson(prof);
                              }
                            }}
                            className={`w-7 h-7 rounded-lg nv-icon-ghost flex items-center justify-center shrink-0 cursor-pointer ${
                              isHydraProtocol(prof.protocol)
                                ? "text-sky-300"
                                : "text-emerald-300"
                            }`}
                            title={
                              isEnigmaKeybookProtocol(prof.protocol)
                                ? "Скачать архив с .nvkey ключ-книгой (ZIP)"
                                : prof.protocol === "amneziawg" ||
                                  prof.protocol === "awg_quic" ||
                                  prof.protocol === "awg_vless" ||
                                  prof.protocol === "awg2" ||
                                  prof.protocol === "wireguard"
                                ? "Скачать .conf для WireGuard / AmneziaVPN"
                                : "Скачать .json конфиг sing-box"
                            }
                          >
                            <Download className="w-3.5 h-3.5" />
                          </button>

                          {(prof.protocol === "amneziawg" || prof.protocol === "awg_quic") && (
                            <button
                              onClick={() => handleProbeAwgPorts(prof.id)}
                              disabled={probingAwgId === prof.id}
                              className="w-7 h-7 rounded-lg nv-icon-ghost text-cyan-300 flex items-center justify-center shrink-0 cursor-pointer"
                              title="Тест портов AWG"
                            >
                              <Zap
                                className={`w-3.5 h-3.5 ${
                                  probingAwgId === prof.id ? "animate-pulse" : ""
                                }`}
                              />
                            </button>
                          )}

                          <button
                            onClick={() => handleCopyUri(prof)}
                            className="w-7 h-7 rounded-lg nv-icon-ghost text-cyan-300 flex items-center justify-center shrink-0 cursor-pointer"
                            title="Скопировать ссылку"
                          >
                            {copiedId === prof.id ? (
                              <Check className="w-3.5 h-3.5 text-emerald-400" />
                            ) : (
                              <Copy className="w-3.5 h-3.5" />
                            )}
                          </button>

                          <button
                            onClick={() => handleOpenEditModal(prof)}
                            className="w-7 h-7 rounded-lg nv-icon-ghost text-slate-200 flex items-center justify-center shrink-0 cursor-pointer"
                            title="Изменить конфигурацию в приложении"
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>

                          <button
                            onClick={() => handleDeleteProfile(prof.id)}
                            className="w-7 h-7 rounded-lg nv-icon-ghost hover:bg-rose-500/18 text-rose-400 flex items-center justify-center shrink-0 cursor-pointer"
                            title="Удалить профиль"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                        )}
                      </div>
                    </div>
                    );
                    })}
                  </>
                )}
              </div>
            </div>
          </div>
        )}

        {/* TAB 4: ROUTING & CORE */}
        {activeTab === "routing" && (() => {
          const isOnlySelectedMode = routing.default_outbound !== "proxy";
          const proxyDomCount = parseRoutingListText(proxyDomainsText).length;
          const proxyIpCount = parseRoutingListText(proxyIpsText).length;
          const directDomCount = parseRoutingListText(directDomainsText).length;
          const directIpCount = parseRoutingListText(directIpsText).length;
          const currentActivePreset = routingPresets.find((p) => p.id === activePresetId) || null;

          return (
            <div key="tab-routing" className="flex-1 overflow-y-auto px-4 py-3.5 space-y-3.5 animate-tab-enter">
              {/* 1. ВЫКЛЮЧАТЕЛЬ РАЗДЕЛЬНОГО ТУННЕЛИРОВАНИЯ */}
              <div data-tour="split-toggle" className="flex items-center justify-between gap-3 pb-2">
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2 flex-wrap">
                    <h2 className="text-[15px] font-bold text-white tracking-tight">
                      Раздельное туннелирование
                    </h2>
                    <span
                      className={`text-[9.5px] px-2 py-0.5 rounded-full font-bold uppercase tracking-wide shrink-0 ${
                        routing.split_tunneling
                          ? isLightTheme
                            ? "bg-cyan-600/14 text-cyan-700"
                            : "bg-cyan-500/16 text-cyan-300"
                          : "nv-vps-chip text-slate-400"
                      }`}
                    >
                      {routing.split_tunneling ? "ВКЛ" : "ВЫКЛ"}
                    </span>
                    {routingAutoSaveState !== "idle" && (
                      <span
                        className={`text-[9.5px] px-2 py-0.5 rounded-full font-semibold shrink-0 ${
                          routingAutoSaveState === "saving"
                            ? "bg-amber-500/15 text-amber-300"
                            : "bg-emerald-500/15 text-emerald-300"
                        }`}
                      >
                        {routingAutoSaveState === "saving" ? "Сохраняю..." : "Сохранено"}
                      </span>
                    )}
                  </div>
                  <p className="text-[11px] text-slate-400 mt-0.5 truncate">
                    {routing.split_tunneling
                      ? "Правила применяются ко всем профилям · автосохранение"
                      : "Выключено — весь трафик идёт через VPN без исключений"}
                  </p>
                </div>

                <div className="flex items-center shrink-0">
                  <button
                    type="button"
                    onClick={handleToggleSplitForProfile}
                    aria-pressed={routing.split_tunneling}
                    className={`w-11 h-6 rounded-full transition-colors p-0.5 shrink-0 cursor-pointer flex items-center ${
                      routing.split_tunneling
                        ? "theme-toggle-on"
                        : "nv-toggle-track"
                    }`}
                    title={
                      routing.split_tunneling
                        ? "Выключить раздельное туннелирование"
                        : "Включить раздельное туннелирование"
                    }
                  >
                    <div
                      className={`w-[18px] h-[18px] rounded-full bg-white shadow-sm transform transition-transform ${
                        routing.split_tunneling ? "translate-x-5" : "translate-x-0"
                      }`}
                    />
                  </button>
                </div>
              </div>

              {/* Уведомление при выключенном раздельном туннелировании */}
              {!routing.split_tunneling && (
                <div
                  className={`px-3 py-2.5 rounded-xl bg-amber-500/10 text-[11px] leading-relaxed flex items-center gap-2.5 ${
                    isLightTheme ? "text-amber-800" : "text-amber-200"
                  }`}
                >
                  <AlertTriangle
                    className={`w-4 h-4 shrink-0 ${isLightTheme ? "text-amber-600" : "text-amber-400"}`}
                  />
                  <span>
                    <b className="font-semibold">Раздельное туннелирование выключено.</b> Включите переключатель выше, чтобы активировать выбранный режим и предустановки.
                  </span>
                </div>
              )}

              {/* 2. ЕДИНЫЙ БЛОК: РЕЖИМ МАРШРУТИЗАЦИИ + СПИСКИ + ПРЕДУСТАНОВКИ */}
              <div
                className={`nv-vps-card rounded-2xl p-3.5 space-y-3.5 transition-all duration-200 ${
                  !routing.split_tunneling
                    ? "opacity-40 pointer-events-none select-none filter grayscale-[30%]"
                    : ""
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-bold uppercase tracking-wider text-slate-400">
                    Режим маршрутизации
                  </span>
                  <span className="text-[10.5px] text-slate-400">
                    {isOnlySelectedMode
                      ? "Через VPN — выбранное (с исключениями)"
                      : "Через VPN — всё, кроме исключений"}
                  </span>
                </div>

                {/* Два режима в одной мягкой плитке (оба с двойным расширенным окном) */}
                <div className="nv-stats-strip grid grid-cols-2 gap-1.5 p-1.5 rounded-xl">
                  <button
                    type="button"
                    onClick={() => {
                      if (!isOnlySelectedMode) {
                        const nextRouting = buildCurrentRoutingObject({
                          default_outbound: "direct",
                        });
                        void syncAndApplyRoutingImmediately(nextRouting);
                      }
                    }}
                    className={`routing-segment-btn rounded-lg px-3 py-2.5 text-left transition-all cursor-pointer flex flex-col justify-between gap-1 ${
                      isOnlySelectedMode ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="text-[12px] font-bold leading-snug">
                        Только выбранное через VPN
                      </span>
                      <span
                        className={`w-4 h-4 rounded-full flex items-center justify-center shrink-0 transition ${
                          isOnlySelectedMode
                            ? "bg-cyan-500 text-white"
                            : isLightTheme
                            ? "bg-slate-200"
                            : "bg-white/10"
                        }`}
                      >
                        {isOnlySelectedMode && <Check className="w-2.5 h-2.5 stroke-[3]" />}
                      </span>
                    </div>
                    <span className="text-[10.5px] opacity-75 leading-snug">
                      Остальное напрямую · исключения доменов и IP внутри VPN-программ
                    </span>
                  </button>

                  <button
                    type="button"
                    onClick={() => {
                      if (isOnlySelectedMode) {
                        const nextRouting = buildCurrentRoutingObject({
                          default_outbound: "proxy",
                        });
                        void syncAndApplyRoutingImmediately(nextRouting);
                      }
                    }}
                    className={`routing-segment-btn rounded-lg px-3 py-2.5 text-left transition-all cursor-pointer flex flex-col justify-between gap-1 ${
                      !isOnlySelectedMode ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="text-[12px] font-bold leading-snug">
                        Весь трафик через VPN
                      </span>
                      <span
                        className={`w-4 h-4 rounded-full flex items-center justify-center shrink-0 transition ${
                          !isOnlySelectedMode
                            ? "bg-cyan-500 text-white"
                            : isLightTheme
                            ? "bg-slate-200"
                            : "bg-white/10"
                        }`}
                      >
                        {!isOnlySelectedMode && <Check className="w-2.5 h-2.5 stroke-[3]" />}
                      </span>
                    </div>
                    <span className="text-[10.5px] opacity-75 leading-snug">
                      Кроме выбранных исключений (мимо VPN) + принудительно через VPN
                    </span>
                  </button>
                </div>

                {/* Двойная полоса счётчиков активных правил для обоих режимов */}
                <div className="nv-stats-strip rounded-xl px-3 py-2 space-y-1.5 text-[11px] font-mono">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-cyan-300 font-sans font-semibold text-[10.5px]">
                      Через VPN
                    </span>
                    <div className="flex items-center gap-2.5 text-slate-400">
                      <span>
                        Прог: <b className="text-white">{proxyProcessesList.length}</b>
                      </span>
                      <span>
                        Дом: <b className="text-white">{proxyDomCount}</b>
                      </span>
                      <span>
                        IP: <b className="text-white">{proxyIpCount}</b>
                      </span>
                    </div>
                  </div>
                  <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-white/6">
                    <span className="text-emerald-300 font-sans font-semibold text-[10.5px]">
                      Мимо VPN (исключения)
                    </span>
                    <div className="flex items-center gap-2.5 text-slate-400">
                      <span>
                        Прог: <b className="text-white">{directProcessesList.length}</b>
                      </span>
                      <span>
                        Дом: <b className="text-white">{directDomCount}</b>
                      </span>
                      <span>
                        IP: <b className="text-white">{directIpCount}</b>
                      </span>
                    </div>
                  </div>
                </div>

                {/* Предустановки маршрутизации */}
                <div className="pt-2 space-y-3 border-t border-white/6">
                  <div className="space-y-2">
                    <div className="min-w-0">
                      <div className="text-[11px] font-bold uppercase tracking-wider text-slate-400 flex items-center gap-2 flex-wrap">
                        <span>Предустановки маршрутизации</span>
                        {status.connected && (
                          <span
                            className={`text-[9.5px] px-2 py-0.5 rounded-full font-semibold normal-case tracking-normal whitespace-nowrap shrink-0 ${
                              isLightTheme
                                ? "bg-emerald-600/14 text-emerald-700"
                                : "bg-emerald-500/15 text-emerald-300"
                            }`}
                          >
                            На лету
                          </span>
                        )}
                      </div>
                      <p className="text-[11px] text-slate-400 mt-0.5">
                        Переключение наборов программ, доменов и IP в один клик
                      </p>
                    </div>
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <button
                        type="button"
                        onClick={() => {
                          void openPopupWindow(
                            "routing_rules",
                            routingProfileId || selectedProfileId || null,
                            isOnlySelectedMode ? "proxy" : "direct"
                          );
                        }}
                        className="h-8 px-3 rounded-xl nv-tonal-btn text-[11px] font-semibold text-cyan-300 flex items-center justify-center gap-1.5 cursor-pointer shrink-0 whitespace-nowrap"
                        title="Открыть расширенное двойное окно настройки маршрутизации"
                      >
                        <Plus className="w-3.5 h-3.5 shrink-0" />
                        <span>Добавить</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleImportPresetFile()}
                        className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-slate-300 hover:text-cyan-200 flex items-center justify-center gap-1 cursor-pointer whitespace-nowrap"
                        title="Импортировать пресет из файла .nvpreset / .json"
                      >
                        <FolderOpen className="w-3.5 h-3.5 shrink-0 text-cyan-400" />
                        <span>Импорт</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleImportPresetFromClipboard()}
                        className="h-8 px-2.5 rounded-xl nv-tonal-btn text-[11px] font-semibold text-slate-300 hover:text-cyan-200 flex items-center justify-center gap-1 cursor-pointer whitespace-nowrap"
                        title="Вставить пресет из буфера обмена (ссылка nvpreset:// или JSON)"
                      >
                        <Copy className="w-3.5 h-3.5 shrink-0 text-cyan-400" />
                        <span>Из буфера</span>
                      </button>
                    </div>
                  </div>

                  {/* Бесшовные чипы предустановок */}
                  {routingPresets.length > 0 ? (
                    <div className="flex flex-wrap items-center gap-1.5">
                      {routingPresets.map((pr) => {
                        const isActive = activePresetId === pr.id;
                        const totalCount =
                          (pr.proxy_processes || []).length +
                          (pr.direct_processes || []).length +
                          (pr.proxy_domains || []).length +
                          (pr.direct_domains || []).length +
                          (pr.proxy_ips || []).length +
                          (pr.direct_ips || []).length;
                        const prTarget = pr.default_outbound === "proxy" ? "direct" : "proxy";
                        return (
                          <div
                            key={pr.id}
                            onClick={() => {
                              if (!isApplyingPreset) void handleSelectPreset(pr);
                            }}
                            aria-disabled={isApplyingPreset}
                            className={`group relative flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-[11.5px] font-medium select-none nv-preset-chip ${
                              isActive ? "is-active" : ""
                            } ${isApplyingPreset ? "opacity-50 cursor-wait" : "cursor-pointer"}`}
                          >
                            {pr.id.includes("games") ? (
                              <Gamepad2
                                className={`w-3.5 h-3.5 shrink-0 ${
                                  isLightTheme ? "text-emerald-600" : "text-emerald-400"
                                }`}
                              />
                            ) : pr.id.includes("discord") ? (
                              <MessageSquare className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
                            ) : pr.id.includes("browser") ? (
                              <Globe className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                            ) : pr.id.includes("media") ? (
                              <Sparkles
                                className={`w-3.5 h-3.5 shrink-0 ${
                                  isLightTheme ? "text-amber-600" : "text-amber-400"
                                }`}
                              />
                            ) : (
                              <Bookmark className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
                            )}
                            <span className="font-semibold truncate max-w-[140px]">{pr.name}</span>
                            <span className="text-[10px] font-mono text-cyan-400 font-bold">
                              {totalCount}
                            </span>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                if (confirmDeletePresetTimerRef.current) {
                                  clearTimeout(confirmDeletePresetTimerRef.current);
                                  confirmDeletePresetTimerRef.current = null;
                                }
                                setConfirmDeletePresetId(null);
                                void openPopupWindow(
                                  "routing_rules",
                                  routingProfileId || selectedProfileId || null,
                                  `${prTarget}|${pr.id}`
                                );
                              }}
                              className="text-slate-400 hover:text-cyan-300 p-1 rounded-md opacity-75 group-hover:opacity-100 transition cursor-pointer"
                              title="Редактировать предустановку"
                            >
                              <Edit3 className="w-3 h-3" />
                            </button>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void handleCopyPresetUri(pr);
                              }}
                              className="text-slate-400 hover:text-emerald-300 p-1 rounded-md opacity-70 group-hover:opacity-100 transition cursor-pointer"
                              title="Скопировать ссылку nvpreset:// (поделиться)"
                            >
                              <Copy className="w-3 h-3" />
                            </button>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void handleExportPresetFile(pr);
                              }}
                              className="text-slate-400 hover:text-sky-300 p-1 rounded-md opacity-70 group-hover:opacity-100 transition cursor-pointer"
                              title="Экспортировать в файл .nvpreset"
                            >
                              <FileDown className="w-3 h-3" />
                            </button>
                            <span
                              className={`ml-1 pl-1.5 border-l inline-flex items-center ${
                                isLightTheme ? "border-slate-400/35" : "border-white/15"
                              }`}
                            >
                              {confirmDeletePresetId === pr.id ? (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    if (confirmDeletePresetTimerRef.current) {
                                      clearTimeout(confirmDeletePresetTimerRef.current);
                                      confirmDeletePresetTimerRef.current = null;
                                    }
                                    setConfirmDeletePresetId(null);
                                    void handleDeletePreset(pr.id);
                                  }}
                                  className="px-1.5 py-0.5 rounded-md bg-rose-500/25 hover:bg-rose-500/35 border border-rose-500/50 text-rose-200 text-[10px] font-bold transition cursor-pointer whitespace-nowrap"
                                  title="Нажмите ещё раз для подтверждения удаления"
                                >
                                  Удалить?
                                </button>
                              ) : (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    setConfirmDeletePresetId(pr.id);
                                    if (confirmDeletePresetTimerRef.current) {
                                      clearTimeout(confirmDeletePresetTimerRef.current);
                                    }
                                    confirmDeletePresetTimerRef.current = setTimeout(() => {
                                      setConfirmDeletePresetId((cur) => (cur === pr.id ? null : cur));
                                      confirmDeletePresetTimerRef.current = null;
                                    }, 3500);
                                  }}
                                  className="text-slate-400 hover:text-rose-400 p-1 rounded-md opacity-55 group-hover:opacity-100 transition cursor-pointer"
                                  title="Удалить пресет (потребуется подтверждение)"
                                >
                                  <Trash2 className="w-3 h-3" />
                                </button>
                              )}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  ) : (
                    <div className="text-[11.5px] text-slate-400 py-1">
                      Предустановок пока нет — нажмите «Добавить», чтобы создать первый набор.
                    </div>
                  )}

                  {/* Нижняя строка: активный пресет */}
                  <div className="pt-2 text-[11px] text-slate-400 flex items-center justify-between gap-2 flex-wrap border-t border-white/6">
                    <div className="flex items-center gap-1.5 truncate min-w-0">
                      <span className="text-slate-400">Активна:</span>
                      <span className="font-semibold text-white truncate">
                        {currentActivePreset?.name || "Пользовательская"}
                      </span>
                    </div>
                    {isApplyingPreset && (
                      <span className="text-[10.5px] text-emerald-400 font-semibold animate-pulse">
                        Применение...
                      </span>
                    )}
                  </div>
                </div>
              </div>
            </div>
          );
        })()}

        {/* TAB 5: SETTINGS & THEMES */}
        {activeTab === "settings" && (
          <LazyErrorBoundary resetKey={activeTab}>
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <SettingsTab
              autoCheckUpdates={autoCheckUpdates}
              autoConnect={autoConnect}
              autoInstallUpdates={autoInstallUpdates}
              autostart={autostart}
              backupBusy={backupBusy}
              batteryOptIgnored={batteryOptIgnored}
              checkWinpkFilterStatus={checkWinpkFilterStatus}
              closeToTray={closeToTray}
              confirmFactoryReset={confirmFactoryReset}
              currentTheme={currentTheme}
              downloadingCore={downloadingCore}
              effectiveThemeId={effectiveThemeId}
              handleDownloadCore={handleDownloadCore}
              handleDownloadWinpkFilter={handleDownloadWinpkFilter}
              handleExportBackup={handleExportBackup}
              handleFactoryReset={handleFactoryReset}
              handleImportBackup={handleImportBackup}
              handleOpenExternalUrl={handleOpenExternalUrl}
              handleQuickSwitchMode={handleQuickSwitchMode}
              handleSelectTheme={handleSelectTheme}
              handleSetWindowScale={handleSetWindowScale}
              handleToggleBlockIpv6={handleToggleBlockIpv6}
              handleToggleKillSwitch={handleToggleKillSwitch}
              handleToggleTlsFragment={handleToggleTlsFragment}
              handleUpdateSystemSettings={handleUpdateSystemSettings}
              handleUpdateTunSetting={handleUpdateTunSetting}
              isLightTheme={isLightTheme}
              isMobilePlatform={isMobilePlatform}
              killExternalVpnOnConnect={killExternalVpnOnConnect}
              language={language}
              mobileAutoTheme={mobileAutoTheme}
              openPopupWindow={openPopupWindow}
              profiles={profiles}
              resetBusy={resetBusy}
              routing={routing}
              setBatteryOptIgnored={setBatteryOptIgnored}
              setConfirmFactoryReset={setConfirmFactoryReset}
              setSettingsCategory={setSettingsCategory}
              settingsCategory={settingsCategory}
              showNotice={showNotice}
              startMinimized={startMinimized}
              status={status}
              t={t}
              windowScale={windowScale}
              winpkChecking={winpkChecking}
              winpkDownloading={winpkDownloading}
              winpkProgress={winpkProgress}
              winpkStatus={winpkStatus}
            />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* TAB 6: ABOUT & DEVELOPER (MoDiE) */}
        {activeTab === "about" && (
          <LazyErrorBoundary resetKey={activeTab}>
          <Suspense fallback={<div className="flex-1 flex items-center justify-center text-xs text-slate-400">Загрузка...</div>}>
            <AboutTab
              appVersion={APP_VERSION}
              appBuild={APP_BUILD}
              currentTheme={currentTheme}
              isMobilePlatform={isMobilePlatform}
              language={language}
              updateInfo={updateInfo}
              checkingUpdate={checkingUpdate}
              installingUpdate={installingUpdate}
              lastUpdateCheck={lastUpdateCheck}
              autoCheckUpdates={autoCheckUpdates}
              autoInstallUpdates={autoInstallUpdates}
              onCheckUpdate={handleCheckUpdate}
              onInstallUpdate={() => void handleInstallUpdate()}
              onUpdateSystemSettings={handleUpdateSystemSettings}
              onOpenExternalUrl={handleOpenExternalUrl}
              onStartOnboardingTour={() => {
                setTourReturnTab("about");
                setActiveTab("dashboard");
                setShowOnboardingTour(true);
              }}
              onOpenArchitectureDoc={(lang) => {
                setArchitectureDocLang(lang);
                setShowArchitectureDoc(true);
              }}
              onOpenPrivacyPolicy={(lang) => {
                setPrivacyPolicyLang(lang);
                setShowPrivacyPolicy(true);
              }}
            />
          </Suspense>
          </LazyErrorBoundary>
        )}

        {/* Mobile Bottom Navigation Bar */}
        {isMobilePlatform && (
          <nav
            style={{
              backgroundColor: "var(--bg-sidebar)",
              borderTopColor: "var(--color-accent-border)",
            }}
            className="mobile-safe-bottom border-t px-1 pt-1.5 grid grid-cols-7 gap-0.5 shrink-0 z-30 select-none"
          >
            {(() => {
              const mobLive = status.connected || status.is_connecting;
              const mobPulsing =
                status.is_connecting || (status.connected && status.is_handshaking);
              const mobProto = getProtocolMeta(
                status.active_protocol || selectedProfile?.protocol || ""
              );
              const mobColor = isLightTheme ? mobProto.accent : mobProto.text;
              const mobStyle: React.CSSProperties | undefined = mobLive
                ? {
                    color: mobColor,
                    background:
                      activeTab === "dashboard"
                        ? mobProto.gradient || mobProto.bg
                        : mobProto.bg,
                    boxShadow:
                      activeTab === "dashboard"
                        ? `0 0 12px ${mobProto.accent}44`
                        : `0 0 8px ${mobProto.accent}24`,
                  }
                : activeTab === "dashboard"
                ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                : undefined;
              return (
                <button
                  type="button"
                  onClick={() => setActiveTab("dashboard")}
                  style={mobStyle}
                  className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition-all duration-300 cursor-pointer ${
                    activeTab === "dashboard" || mobLive ? "font-bold" : "text-slate-400"
                  }`}
                >
                  <Shield
                    className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                      activeTab === "dashboard" ? "scale-[1.18]" : "scale-100"
                    } ${mobPulsing ? "animate-pulse" : ""}`}
                  />
                  <span className="text-[8.5px] leading-none truncate max-w-full">
                    {language === "en" ? "Home" : "Главная"}
                  </span>
                </button>
              );
            })()}

            <button
              type="button"
              onClick={() => setActiveTab("premium")}
              style={
                activeTab === "premium"
                  ? { color: "#fbbf24", backgroundColor: "rgba(245, 158, 11, 0.14)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition cursor-pointer ${
                activeTab === "premium" ? "font-bold text-amber-300" : "text-amber-400/80"
              }`}
            >
              <div className="relative">
                <Crown
                  className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                    activeTab === "premium" ? "scale-[1.18]" : "scale-100"
                  }`}
                />
                {premiumState.status === "active" && (
                  <span className="absolute -top-0.5 -right-1 w-1.5 h-1.5 rounded-full bg-amber-400 shadow-[0_0_5px_#fbbf24]" />
                )}
              </div>
              <span className="text-[8.5px] leading-none truncate max-w-full">
                {language === "en" ? "Premium" : "Премиум"}
              </span>
            </button>

            <button
              type="button"
              disabled={!hasTunnelsOrVps}
              onClick={() => {
                if (!hasTunnelsOrVps) return;
                setActiveTab("profiles");
              }}
              style={
                activeTab === "profiles" && hasTunnelsOrVps
                  ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition ${
                !hasTunnelsOrVps
                  ? "text-slate-600 opacity-35 cursor-not-allowed"
                  : activeTab === "profiles"
                  ? "font-bold cursor-pointer"
                  : "text-slate-400 cursor-pointer"
              }`}
            >
              <Layers
                className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                  activeTab === "profiles" ? "scale-[1.18]" : "scale-100"
                }`}
              />
              <span className="text-[8.5px] leading-none truncate max-w-full">
                {t.navProfiles}
              </span>
            </button>

            <button
              type="button"
              disabled={!hasTunnelsOrVps}
              onClick={() => {
                if (!hasTunnelsOrVps) return;
                if (selectedProfileId) switchRoutingProfile(selectedProfileId);
                setActiveTab("routing");
              }}
              style={
                activeTab === "routing" && hasTunnelsOrVps
                  ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition ${
                !hasTunnelsOrVps
                  ? "text-slate-600 opacity-35 cursor-not-allowed"
                  : activeTab === "routing"
                  ? "font-bold cursor-pointer"
                  : "text-slate-400 cursor-pointer"
              }`}
            >
              <div className="relative">
                <Globe
                  className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                    activeTab === "routing" ? "scale-[1.18]" : "scale-100"
                  }`}
                />
                {hasTunnelsOrVps && routing.split_tunneling && (
                    <span className="absolute -top-0.5 -right-1 w-1.5 h-1.5 rounded-full bg-cyan-400 shadow-[0_0_5px_#22d3ee]" />
                  )}
              </div>
              <span className="text-[8.5px] leading-none truncate max-w-full">
                {language === "en" ? "Split" : "Обход"}
              </span>
            </button>

            <button
              type="button"
              onClick={() => setActiveTab("vps")}
              style={
                activeTab === "vps"
                  ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition cursor-pointer ${
                activeTab === "vps" ? "font-bold" : "text-slate-400"
              }`}
            >
              <Server
                className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                  activeTab === "vps" ? "scale-[1.18]" : "scale-100"
                }`}
              />
              <span className="text-[8.5px] leading-none truncate max-w-full">VPS/+</span>
            </button>

            <button
              type="button"
              onClick={() => setActiveTab("settings")}
              style={
                activeTab === "settings"
                  ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition cursor-pointer ${
                activeTab === "settings" ? "font-bold" : "text-slate-400"
              }`}
            >
              <Settings
                className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                  activeTab === "settings" ? "scale-[1.18]" : "scale-100"
                }`}
              />
              <span className="text-[8.5px] leading-none truncate max-w-full">
                {language === "en" ? "Options" : "Опции"}
              </span>
            </button>

            <button
              type="button"
              onClick={() => setActiveTab("about")}
              style={
                !updateInfo?.has_update && activeTab === "about"
                  ? { color: "var(--color-accent)", backgroundColor: "var(--color-accent-bg)" }
                  : undefined
              }
              className={`relative py-1.5 px-0.5 rounded-xl flex flex-col items-center justify-center gap-0.5 transition cursor-pointer ${
                updateInfo?.has_update
                  ? "text-amber-400 font-bold"
                  : activeTab === "about"
                  ? "font-bold"
                  : "text-slate-400"
              }`}
            >
              <Info
                className={`w-[18px] h-[18px] shrink-0 transition-transform duration-200 ease-out ${
                  activeTab === "about" ? "scale-[1.18]" : "scale-100"
                }`}
              />
              <span className="text-[8.5px] leading-none truncate max-w-full">
                {language === "en" ? "About" : "О нас"}
              </span>
            </button>
          </nav>
        )}

      </main>

      {/* Mobile Full-Screen Popup Overlay */}
      {isMobilePlatform && popupMode && allPopupModes.includes(popupMode) && renderPopupScreen(true)}

      {/* Minimized Mobile Background Update Pill */}
      {installingUpdate && isMobilePlatform && updateOverlayMinimized && (() => {
        const stage = updateProgress?.stage || "downloading";
        const downloaded = updateProgress?.downloaded ?? 0;
        const total = (updateProgress?.total && updateProgress.total > 0)
          ? updateProgress.total
          : (updateInfo?.asset_size ?? 0);
        const rawPercent = updateProgress?.percent ?? (total > 0 ? (downloaded / total) * 100 : 0);
        const clampedPercent = Math.max(0, Math.min(100, rawPercent));
        return (
          <button
            type="button"
            onClick={() => setUpdateOverlayMinimized(false)}
            className="fixed left-3 right-3 bottom-16 z-[190] rounded-2xl border border-cyan-500/40 bg-slate-950/95 backdrop-blur-md px-3.5 py-2.5 shadow-xl shadow-cyan-500/20 flex items-center gap-3 text-left"
          >
            <div className="w-8 h-8 rounded-xl bg-cyan-500/20 border border-cyan-400/30 flex items-center justify-center shrink-0">
              <Download className="w-4 h-4 text-cyan-400 animate-bounce" />
            </div>
            <div className="min-w-0 flex-1 space-y-1">
              <div className="flex items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-white truncate">
                  {stage === "ready" ? "Обновление готово к установке" : "Фоновая загрузка обновления"}
                </span>
                <span className="font-mono font-bold text-cyan-400 shrink-0">
                  {stage === "ready" ? "100%" : `${Math.round(clampedPercent)}%`}
                </span>
              </div>
              <div className="w-full h-1.5 rounded-full bg-slate-800 overflow-hidden">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-cyan-500 to-indigo-500 transition-all duration-200"
                  style={{ width: `${Math.max(4, clampedPercent)}%` }}
                />
              </div>
            </div>
          </button>
        );
      })()}

      {/* Full-Screen Blurred App Update Overlay */}
      {installingUpdate && (!isMobilePlatform || !updateOverlayMinimized) && (() => {
        const stage = updateProgress?.stage || "connecting";
        const downloaded = updateProgress?.downloaded ?? 0;
        const total = (updateProgress?.total && updateProgress.total > 0)
          ? updateProgress.total
          : (updateInfo?.asset_size ?? 0);
        const speedBps = updateProgress?.speed_bps ?? 0;
        const rawPercent = updateProgress?.percent ?? (total > 0 ? (downloaded / total) * 100 : 0);
        const clampedPercent = Math.max(0, Math.min(100, rawPercent));
        const isIndeterminate = stage === "connecting" || (stage === "downloading" && total === 0 && downloaded === 0);
        const displayVersion = updateProgress?.version || updateInfo?.latest_version || APP_VERSION;
        const displayAssetName = updateProgress?.asset_name || updateInfo?.asset_name || "";
        const stageLabel =
          stage === "connecting"
            ? "Подключение к серверу обновлений..."
            : stage === "downloading"
            ? "Скачивание обновления..."
            : stage === "verifying"
            ? "Проверка целостности файла..."
            : stage === "ready"
            ? "Обновление скачано и готово к установке"
            : stage === "installing"
            ? "Установка обновления..."
            : stage === "restarting"
            ? "Перезапуск NeuroVeil VPN..."
            : "Обновление приложения...";

        return (
          <div className="app-update-overlay fixed inset-0 z-[200] flex flex-col items-center justify-center p-6 select-none">
            <div className="w-full max-w-sm flex flex-col items-center text-center space-y-5">
              {/* Glowing Logo */}
              <div className="relative">
                <div className="update-overlay-glow absolute -inset-3 rounded-3xl blur-xl animate-pulse" />
                <div className="update-overlay-logo-box relative w-24 h-24 rounded-3xl overflow-hidden border-2 p-2.5 flex items-center justify-center">
                  <img
                    src={appIconLogo}
                    alt="NeuroVeil VPN"
                    className="w-full h-full object-cover rounded-2xl pointer-events-none"
                  />
                </div>
              </div>

              {/* Title & Version */}
              <div className="space-y-1.5">
                <h2 className="update-overlay-title text-lg font-bold tracking-tight">
                  Обновление NeuroVeil VPN
                </h2>
                <div className="flex items-center justify-center gap-2 flex-wrap">
                  <span className="update-overlay-badge text-[11px] px-2.5 py-0.5 rounded-full border font-mono font-semibold">
                    v{displayVersion}
                  </span>
                  {displayAssetName && (
                    <span className="update-overlay-muted text-[11px] font-mono truncate max-w-[220px]">
                      {displayAssetName}
                    </span>
                  )}
                </div>
                <p className="update-overlay-sub text-xs pt-1">{stageLabel}</p>
              </div>

              {/* Progress Bar */}
              <div className="w-full space-y-2">
                <div className="update-overlay-track w-full h-2.5 rounded-full border overflow-hidden shadow-inner">
                  <div
                    className={`update-overlay-bar h-full rounded-full transition-all duration-200 ease-out ${
                      isIndeterminate ? "animate-pulse" : ""
                    }`}
                    style={{
                      width: isIndeterminate ? "35%" : `${Math.max(2, clampedPercent)}%`,
                    }}
                  />
                </div>

                {/* Size & Speed Stats */}
                <div className="update-overlay-sub flex items-center justify-between text-[11px] font-mono gap-2">
                  <span className="truncate">
                    {total > 0
                      ? `${formatBytes(downloaded)} / ${formatBytes(total)}`
                      : downloaded > 0
                      ? `Скачано: ${formatBytes(downloaded)}`
                      : "Определение размера..."}
                  </span>
                  <span className="update-overlay-accent shrink-0 font-semibold">
                    {total > 0 || clampedPercent > 0 ? `${Math.round(clampedPercent)}%` : "..."}
                    {stage === "downloading" && speedBps > 0 ? ` • ${formatBytes(speedBps)}/с` : ""}
                  </span>
                </div>
              </div>

              {isMobilePlatform && stage === "ready" ? (
                <div className="w-full flex flex-col gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => void handleInstallDownloadedApk()}
                    className="w-full py-2.5 px-4 rounded-xl bg-gradient-to-r from-emerald-500 to-cyan-500 text-slate-950 font-bold text-xs shadow-lg shadow-emerald-500/25 active:scale-[0.99] transition"
                  >
                    Установить обновление
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setInstallingUpdate(false);
                      setUpdateOverlayMinimized(false);
                    }}
                    className="w-full py-2 px-4 rounded-xl border border-slate-700/80 text-slate-300 text-xs font-medium"
                  >
                    Позже
                  </button>
                </div>
              ) : isMobilePlatform ? (
                <div className="w-full space-y-3 pt-1">
                  <p className="update-overlay-muted text-[10px] leading-relaxed">
                    Экран удерживается активным. Если заблокировать телефон или свернуть приложение — загрузка продолжится в фоне.
                  </p>
                  <div className="flex items-center justify-center gap-2.5">
                    <button
                      type="button"
                      onClick={() => setUpdateOverlayMinimized(true)}
                      className="px-3.5 py-1.5 rounded-xl border border-cyan-500/35 bg-cyan-500/10 text-cyan-300 text-xs font-medium active:scale-[0.98] transition"
                    >
                      Свернуть в фон
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleCancelBackgroundUpdate()}
                      className="px-3.5 py-1.5 rounded-xl border border-rose-500/30 bg-rose-500/10 text-rose-300 text-xs font-medium active:scale-[0.98] transition"
                    >
                      Отменить
                    </button>
                  </div>
                </div>
              ) : (
                <p className="update-overlay-muted text-[10px]">
                  Пожалуйста, не закрывайте окно — приложение перезапустится автоматически
                </p>
              )}
            </div>
          </div>
        );
      })()}
      {/* First-Launch Welcome Overlay (styled identically to the update overlay) */}
      {showWelcomeOverlay && !installingUpdate && !showOnboardingTour && (
        <div
          className="app-update-overlay fixed inset-0 z-[195] flex flex-col items-center justify-center p-5 overflow-y-auto select-none animate-fade-in"
          role="dialog"
          aria-modal="true"
          aria-label={language === "en" ? "Welcome to NeuroVeil VPN" : "Добро пожаловать в NeuroVeil VPN"}
        >
          <div className="w-full max-w-sm flex flex-col items-center text-center space-y-4 my-auto">
            {/* Glowing Logo */}
            <div className="relative">
              <div className="update-overlay-glow absolute -inset-3 rounded-3xl blur-xl animate-pulse" />
              <div className="update-overlay-logo-box relative w-20 h-20 rounded-3xl overflow-hidden border-2 p-2 flex items-center justify-center">
                <img
                  src={appIconLogo}
                  alt="NeuroVeil VPN"
                  className="w-full h-full object-cover rounded-2xl pointer-events-none"
                />
              </div>
            </div>

            {/* Title, Badge & Description */}
            <div className="space-y-2">
              <h2 className="update-overlay-title text-xl font-extrabold tracking-tight">
                {language === "en" ? "Welcome to NeuroVeil VPN" : "Добро пожаловать в NeuroVeil VPN"}
              </h2>
              <div className="flex items-center justify-center gap-2 flex-wrap">
                <span className="update-overlay-badge text-[11px] px-2.5 py-0.5 rounded-full border font-mono font-semibold">
                  v{APP_VERSION}
                </span>
                <span className="update-overlay-muted text-[11px] font-medium">
                  MoDiE Software
                </span>
              </div>
              <p className="update-overlay-sub text-xs leading-relaxed pt-0.5 max-w-[320px] mx-auto">
                {language === "en"
                  ? "Next-generation privacy client for Windows and Android."
                  : "Защищённый VPN-клиент нового поколения для Windows и Android."}
              </p>
            </div>

            {/* Compact Feature Highlights */}
            <div className="update-overlay-card w-full rounded-2xl border p-3 text-left space-y-2">
              <div className="flex items-start gap-2.5">
                <ShieldCheck className="w-4 h-4 text-emerald-500 shrink-0 mt-0.5" />
                <div className="min-w-0">
                  <div className="update-overlay-title text-[11.5px] font-bold leading-tight">
                    {language === "en" ? "8 Modern Protocols" : "8 современных протоколов"}
                  </div>
                  <div className="update-overlay-sub text-[10.5px] leading-snug mt-0.5">
                    {language === "en"
                      ? "Veil Hybrid, Obscure Stealth, Hydra v2, VLESS Reality, AmneziaWG & Hysteria 2"
                      : "Veil Hybrid, Obscure Stealth, Hydra v2, VLESS Reality, AmneziaWG и Hysteria 2"}
                  </div>
                </div>
              </div>

              <div className="flex items-start gap-2.5">
                <Globe className="update-overlay-accent w-4 h-4 shrink-0 mt-0.5" />
                <div className="min-w-0">
                  <div className="update-overlay-title text-[11.5px] font-bold leading-tight">
                    {language === "en" ? "Smart Split Tunneling & Presets" : "Раздельное туннелирование и пресеты"}
                  </div>
                  <div className="update-overlay-sub text-[10.5px] leading-snug mt-0.5">
                    {language === "en"
                      ? "Per-app, domain & IP routing with direct exclusions switched live in 1 click"
                      : "Правила по программам, доменам и IP с исключениями и переключением «на лету»"}
                  </div>
                </div>
              </div>

              <div className="flex items-start gap-2.5">
                <Layers className="w-4 h-4 text-teal-500 shrink-0 mt-0.5" />
                <div className="min-w-0">
                  <div className="update-overlay-title text-[11.5px] font-bold leading-tight">
                    {language === "en"
                      ? isMobilePlatform
                        ? "Native Android VpnService"
                        : "WinpkFilter, WinTun & Proxy Modes"
                      : isMobilePlatform
                      ? "Нативный Android VpnService"
                      : "Режимы WinpkFilter, TUN и Proxy"}
                  </div>
                  <div className="update-overlay-sub text-[10.5px] leading-snug mt-0.5">
                    {language === "en"
                      ? isMobilePlatform
                        ? "Built-in libbox core with per-app filtering, QR scanner & quick tile"
                        : "Route only selected apps through VPN while games & other apps run natively"
                      : isMobilePlatform
                      ? "Встроенное ядро libbox, выбор приложений, QR-сканер и плитка быстрых настроек"
                      : "Выбранные программы идут в VPN, а игры и остальные приложения — напрямую в ядре"}
                  </div>
                </div>
              </div>

              <div className="flex items-start gap-2.5">
                <Server className="w-4 h-4 text-amber-500 shrink-0 mt-0.5" />
                <div className="min-w-0">
                  <div className="update-overlay-title text-[11.5px] font-bold leading-tight">
                    {language === "en" ? "1-Click VPS Deploy & Premium" : "Свой VPS в 1 клик и Premium"}
                  </div>
                  <div className="update-overlay-sub text-[10.5px] leading-snug mt-0.5">
                    {language === "en"
                      ? "Import existing keys, deploy your own VPS over SSH, or use Premium locations"
                      : "Импорт ключей с проверкой, автодеплой собственного VPS или готовые локации Premium"}
                  </div>
                </div>
              </div>
            </div>

            {/* Action Buttons */}
            <div className="w-full max-w-[270px] flex flex-col gap-2.5 pt-1">
              <button
                type="button"
                onClick={() => dismissWelcomeOverlay(true)}
                className="update-overlay-primary-btn w-full h-10 px-4 rounded-xl font-bold text-xs flex items-center justify-center gap-2 transition cursor-pointer active:scale-[0.99]"
              >
                <Sparkles className="w-4 h-4 shrink-0" />
                <span>{language === "en" ? "Start Tutorial" : "Пройти обучение"}</span>
              </button>
              <button
                type="button"
                onClick={() => dismissWelcomeOverlay(false)}
                className="update-overlay-secondary-btn w-full h-9 px-4 rounded-xl border text-xs font-medium transition cursor-pointer"
              >
                {language === "en" ? "Skip for now" : "Пропустить"}
              </button>
            </div>

            <p className="update-overlay-muted text-[10px]">
              {language === "en"
                ? "You can reopen the tutorial anytime in About"
                : "Обучение всегда можно запустить повторно в разделе «О программе»"}
            </p>
          </div>
        </div>
      )}

      {showPrivacyPolicy && (
        <LazyErrorBoundary resetKey={`privacy|${privacyPolicyLang}`}>
        <Suspense fallback={null}>
          <PrivacyPolicyModal
            open={showPrivacyPolicy}
            initialLang={privacyPolicyLang}
            isLightTheme={isLightTheme}
            onClose={() => setShowPrivacyPolicy(false)}
            onOpenExternalUrl={handleOpenExternalUrl}
          />
        </Suspense>
        </LazyErrorBoundary>
      )}
      {showArchitectureDoc && (
        <LazyErrorBoundary resetKey={`arch|${architectureDocLang}`}>
        <Suspense fallback={null}>
          <AppArchitectureModal
            open={showArchitectureDoc}
            initialLang={architectureDocLang}
            isLightTheme={isLightTheme}
            onClose={() => setShowArchitectureDoc(false)}
            onOpenExternalUrl={handleOpenExternalUrl}
          />
        </Suspense>
        </LazyErrorBoundary>
      )}
      {showOnboardingTour && (
        <LazyErrorBoundary resetKey={`tour|${language}`}>
        <Suspense fallback={null}>
          <OnboardingTour
            open={showOnboardingTour}
            language={language}
            isMobilePlatform={isMobilePlatform}
            isLightTheme={isLightTheme}
            hasDashboardProfiles={hasTunnelsOrVps}
            onSelectTab={(tab) => {
              if (tab === "settings") {
                setSettingsCategory("all");
              }
              setActiveTab(tab);
            }}
            onClose={(completed) => {
              setShowOnboardingTour(false);
              setActiveTab(completed ? "dashboard" : tourReturnTab);
            }}
          />
        </Suspense>
        </LazyErrorBoundary>
      )}
    </div>
  );
}