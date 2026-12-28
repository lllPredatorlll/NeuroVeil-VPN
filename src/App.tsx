import { useEffect, useMemo, useState, useRef } from "react";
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
  FileCode,
  FileText,
  Cpu,
  Search,
  QrCode,
  ScanLine,
  Smartphone,
  FileDown,
  UserPlus,
  Key,
  Minus,
  Square,
  X,
  Palette,
  Languages,
  Info,
  Monitor,
  Shield,
  ShieldCheck,
  Edit3,
  Sliders,
  ShieldAlert,
  ExternalLink,
  MessageSquare,
  Layers,
  Radio,
  Save,
  Gamepad2,
  Bookmark,
  RotateCcw,
  ChevronLeft,
  ChevronDown,
  ChevronUp,
  Archive,
  Play,
  LogOut,
  Box,
  Gauge,
  MapPin,
  BarChart3,
  Clock,
  Crown,
  ChevronRight,
} from "lucide-react";
import QRCode from "qrcode";
import appIconLogo from "./assets/app-icon.png";
import nvConnectLogo from "./assets/nv-connect-logo.png";
import modieSoftwareLogo from "./assets/modie-software-logo.jpg";
import { THEMES, resolveThemeId } from "./themes";
import { LOCALES, Language } from "./locales";
import { PrivacyPolicyModal } from "./components/PrivacyPolicyModal";
import { AppArchitectureModal } from "./components/AppArchitectureModal";
import { OnboardingTour } from "./components/OnboardingTour";
import {
  TrafficStatsStrip,
  getLiveTrafficSnapshot,
  publishTrafficSnapshot,
} from "./components/TrafficStatsStrip";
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
  formatBpsToMbps,
  formatTelemetryTime,
  getRandomInt,
  generateRandomAwg31Params,
  downloadTextFile,
  parseIntOrFallback,
  parseRoutingListText,
} from "./utils/formatters";
import {
  LIGHT_PROTOCOL_COLORS,
  getProtocolMeta,
  getProtocolBadgeStyle,
  getProtocolPowerTheme,
  getProtocolUriScheme,
  VPS_DEVICE_PROTOCOLS,
  VpsDeviceProtocolId,
  isProtocolAvailableInContainer,
  POPULAR_RU_ANDROID_PACKAGES,
} from "./utils/protocols";
import { ProtocolBadge } from "./components/ProtocolBadge";
import { PremiumBuyPopup, PremiumTab } from "./components/PremiumTab";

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
  }>(() => {
    const sp = new URLSearchParams(window.location.search);
    return {
      mode: sp.get("popup"),
      profileId: sp.get("profileId"),
      submode: sp.get("submode"),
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
  const loadedEditKeyRef = useRef<string | null>(null);
  const routingLoadedForPidRef = useRef<string | null>(null);

  const initialIsAndroid =
    typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);
  const [isMobilePlatform, setIsMobilePlatform] = useState<boolean>(initialIsAndroid);
  const isMobilePlatformRef = useRef<boolean>(initialIsAndroid);
  const [batteryOptIgnored, setBatteryOptIgnored] = useState<boolean>(true);
  const [batteryBannerDismissed, setBatteryBannerDismissed] = useState<boolean>(false);
  const mobilePopupStackRef = useRef<
    { mode: string; profileId: string | null; submode: string | null }[]
  >([]);

  const openPopupWindow = async (
    mode: string,
    profileId?: string | null,
    submode?: string | null
  ) => {
    if (isMobilePlatformRef.current) {
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      if (mode === "routing_rules") {
        routingLoadedForPidRef.current = null;
        loadedPresetDraftKeyRef.current = null;
      }
      const entry = {
        mode,
        profileId: profileId ?? null,
        submode: submode ?? null,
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
  };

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
      const nextStack = mobilePopupStackRef.current.slice(0, -1);
      mobilePopupStackRef.current = nextStack;
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      const top =
        nextStack.length > 0
          ? nextStack[nextStack.length - 1]
          : { mode: null, profileId: null, submode: null };
      setPopupParams(top);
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

  // Window Opacity State (70% - 100%)
  const [windowOpacity, setWindowOpacity] = useState<number>(() => {
    try {
      const saved =
        localStorage.getItem("neuroveil_window_opacity") ||
        localStorage.getItem("aegis_window_opacity");
      if (!saved) return 100;
      const parsed = Number.parseInt(saved, 10);
      return Number.isFinite(parsed) ? Math.max(70, Math.min(100, parsed)) : 100;
    } catch {
      return 100;
    }
  });

  const handleUpdateOpacity = (val: number) => {
    const clamped = Math.max(70, Math.min(100, val));
    setWindowOpacity(clamped);
    try {
      localStorage.setItem("neuroveil_window_opacity", String(clamped));
    } catch {}
    invoke("emit_window_event", { event: "ui-prefs-updated", payload: {} }).catch(() => {});
  };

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
    if (isMobilePlatform) return;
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
  const presetNameInputRef = useRef<HTMLInputElement | null>(null);
  const loadedPresetDraftKeyRef = useRef<string | null>(null);
  const [isApplyingPreset, setIsApplyingPreset] = useState(false);
  const [updatingRuRulesets, setUpdatingRuRulesets] = useState(false);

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
        window_opacity: windowOpacity,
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
        if (
          typeof res.ui_prefs.window_opacity === "number" &&
          Number.isFinite(res.ui_prefs.window_opacity)
        ) {
          const op = Math.max(70, Math.min(100, res.ui_prefs.window_opacity));
          setWindowOpacity(op);
          try {
            localStorage.setItem("neuroveil_window_opacity", String(op));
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
      setWindowOpacity(100);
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
    setStatus((prev) => {
      const prevLogs = prev.logs || [];
      const nextLogs = st.logs || [];
      const sameLogs =
        prevLogs.length === nextLogs.length &&
        (prevLogs.length === 0 || prevLogs[prevLogs.length - 1] === nextLogs[nextLogs.length - 1]);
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
      return st;
    });
    const wasConnectingBg = prevConnectingStatusRef.current;
    const isConnectingBg = !st.connected && Boolean(st.is_connecting);
    prevConnectingStatusRef.current = isConnectingBg;

    const prevLogLen = lastStatusLogsLenRef.current;
    const curLogs = st.logs || [];
    lastStatusLogsLenRef.current = curLogs.length;

    if (wasConnectingBg && !st.connected && !isConnectingBg && curLogs.length > prevLogLen) {
      const fresh = curLogs.slice(prevLogLen);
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

      // If active profile was updated while connected, restart with updated parameters without rotating ListenPort
      if (status.connected && status.active_profile_id === updatedProfile.id) {
        showNotice("info", "Переподключение туннеля с новыми параметрами...");
        const st = await invoke<VpnStatus>("connect_vpn", {
          profileId: updatedProfile.id,
          mode: routing.mode,
          splitTunneling: routing.split_tunneling,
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
        applyStatusUpdate(st);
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

  const handleToggleBypassRu = async () => {
    const nextVal = !(routing.bypass_ru ?? true);
    const nextRouting = buildCurrentRoutingObject({ bypass_ru: nextVal });
    await syncAndApplyRoutingImmediately(nextRouting);
    showNotice(
      "success",
      nextVal
        ? "Российские сайты и IP (geoip-ru + geosite-ru) идут напрямую мимо VPN"
        : "Автообход российских сайтов и IP отключён"
    );
  };

  const handleUpdateRuRulesets = async () => {
    if (updatingRuRulesets) return;
    setUpdatingRuRulesets(true);
    try {
      const msg = await invoke<string>("update_ru_rulesets");
      showNotice("success", msg);
    } catch (err: any) {
      showNotice("error", `Не удалось обновить базу РФ: ${String(err)}`);
    } finally {
      setUpdatingRuRulesets(false);
    }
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
          applyStatusUpdate(st);
          showNotice("success", `${noticeMsg} (адаптер переподключён)`);
        } finally {
          setConnecting(false);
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
          (appState.profiles.length > 0 ? appState.profiles[0].id : "");
        if (initialPid) {
          setSelectedProfileId(initialPid);
          setRoutingProfileId(initialPid);
        }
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
            ssh_private_key:
              appState.saved_vps!.ssh_private_key || prev.ssh_private_key || "",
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
          pendingTrafficDeltaRef.current = { pid: null, up: 0, down: 0 };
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
    const interval = setInterval(() => {
      void pollStatusOnce();
    }, 1000);
    const handleVisibilityPoll = () => {
      if (!document.hidden) {
        void pollStatusOnce();
      }
    };
    document.addEventListener("visibilitychange", handleVisibilityPoll);

    const syncPrefsFromStorage = () => {
      try {
        const th = localStorage.getItem("neuroveil_theme") || localStorage.getItem("aegis_theme");
        if (th) setCurrentThemeId(resolveThemeId(th));
        const lg = localStorage.getItem("neuroveil_lang") as Language | null;
        if (lg) setLanguage(lg);
        const op =
          localStorage.getItem("neuroveil_window_opacity") ||
          localStorage.getItem("aegis_window_opacity");
        if (op) {
          const parsedOp = Number.parseInt(op, 10);
          if (Number.isFinite(parsedOp)) {
            setWindowOpacity(Math.max(70, Math.min(100, parsedOp)));
          }
        }
      } catch {}
    };
    window.addEventListener("storage", syncPrefsFromStorage);

    const handlePopState = () => {
      if (!isMobilePlatformRef.current) return;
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

    const unlistenPromise = listen<string>("vps-log", (event) => {
      if (!cancelled) setVpsLogs((prev) => [...prev, event.payload]);
    });

    const unlistenUpdateProgressPromise = listen<AppUpdateProgressEvent>(
      "app-update-progress",
      (event) => {
        if (!cancelled) setUpdateProgress(event.payload);
      }
    );

    const unlistenStatePromise = listen("state-updated", () => {
      if (!cancelled) void init(false);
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
      loadedQrKeyRef.current = null;
      loadedEditKeyRef.current = null;
      setPopupParams((prev) => ({
        mode: event.payload.mode || prev.mode,
        profileId: event.payload.profileId ?? null,
        submode: event.payload.submode ?? null,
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
      clearInterval(interval);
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
      if (cancelled || busy) return;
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
    vpsLogEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [vpsLogs]);

  useEffect(() => {
    if (popupMode === "logs") {
      coreLogEndRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  }, [popupMode, status.logs.length]);

  useEffect(() => {
    if (popupParams.mode !== "qr") return;
    const key = popupParams.profileId || "__first__";
    if (loadedQrKeyRef.current === key) return;
    let cancelled = false;
    (async () => {
      let target: VpnProfile | undefined = profiles.find((p) => p.id === popupParams.profileId);
      if (!target) {
        try {
          const pending = await invoke<VpnProfile | null>("take_pending_qr_profile");
          if (pending && (!popupParams.profileId || pending.id === popupParams.profileId)) {
            target = pending;
          }
        } catch {}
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
  }, [popupParams.mode, popupParams.profileId, profiles]);

  useEffect(() => {
    if (popupParams.mode !== "edit" || profiles.length === 0) return;
    const sub = popupParams.submode === "text" ? "text" : "visual";
    const key = `${popupParams.profileId || "__first__"}:${sub}`;
    if (loadedEditKeyRef.current === key) return;
    const target = profiles.find((p) => p.id === popupParams.profileId) || profiles[0];
    if (target) {
      loadedEditKeyRef.current = key;
      void loadEditProfile(target, sub);
    }
  }, [popupParams.mode, popupParams.profileId, popupParams.submode, profiles]);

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
      void invoke("cancel_connection_speed_test").catch(() => {});
      unlistenPromise.then((u) => u()).catch(() => {});
    };
  }, [popupParams.mode]);

  useEffect(() => {
    if (popupParams.mode !== "speedtest" || speedTestSubTab !== "analytics") return;
    void loadTelemetryReport(false);
    const id = window.setInterval(() => {
      void loadTelemetryReport(false);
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
    const tick = () => setClockNowSec(Math.floor(Date.now() / 1000));
    const timer = window.setInterval(tick, 60_000);
    window.addEventListener("focus", tick);
    document.addEventListener("visibilitychange", tick);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", tick);
      document.removeEventListener("visibilitychange", tick);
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
      void silentSync(14 * 60 * 1000);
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
  const dashboardProfiles = profiles.filter((p) => p.pinned_on_pc !== false);
  const effectiveDashboardProfiles = dashboardProfiles.length > 0 ? dashboardProfiles : profiles;
  const visibleDashboardProfiles = [...premiumDisplayProfiles, ...effectiveDashboardProfiles];

  const effectiveClientProfiles = dashboardProfiles.length > 0 ? dashboardProfiles : profiles;
  const visibleClientProfiles = [...premiumDisplayProfiles, ...effectiveClientProfiles];
  const allSelectableProfiles = [...premiumDisplayProfiles, ...profiles];
  const totalVisibleTunnelCount = visibleDashboardProfiles.length;

  const selectedProfile =
    visibleDashboardProfiles.find((p) => p.id === selectedProfileId) ||
    allSelectableProfiles.find((p) => p.id === selectedProfileId) ||
    visibleDashboardProfiles[0] ||
    allSelectableProfiles[0] ||
    null;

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
      status.active_profile_id !== profileId
    ) {
      if (target && !validateProfileBeforeConnect(target)) {
        return;
      }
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
        showNotice("error", String(err));
      } finally {
        setConnecting(false);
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
    if (!isMobilePlatform && routing.mode === "winpkfilter") {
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
          applyStatusUpdate(st);
          showNotice("info", `Режим переключен: ${modeLabel}`);
        } catch (err: any) {
          showNotice("error", String(err));
        } finally {
          setConnecting(false);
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
        const activePid = status.active_profile_id || selectedProfile.id;
        const isPremActive = Boolean(
          selectedProfile.is_premium ||
            (premiumState.safe_profiles || []).some((p) => p.id === activePid)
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
        applyStatusUpdate(st);
        showNotice(
          "info",
          nextSplit
            ? "Раздельное туннелирование включено"
            : "Раздельное туннелирование выключено (весь трафик через VPN)"
        );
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
    if (creds.ssh_auth_mode === "key") {
      return Boolean(creds.ssh_private_key && creds.ssh_private_key.trim().length > 0);
    }
    return Boolean(
      (creds.password && creds.password.trim().length > 0) ||
        (creds.ssh_private_key && creds.ssh_private_key.trim().length > 0)
    );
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
    if (vpsCreds.setup_ssh_key_on_deploy && !(vpsCreds.ssh_private_key || "").trim()) {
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
    const raw = uriInput.trim();
    if (!raw) {
      showNotice("error", "Вставьте ссылку-ключ или текст конфигурации");
      return;
    }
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
      setTimeout(() => setCopiedId(null), 2000);
      showNotice("info", "Ссылка профиля скопирована в буфер обмена");
    } catch {
      showNotice("error", "Не удалось скопировать ссылку в буфер обмена");
    }
  };

  const loadQrForProfile = async (profile: VpnProfile) => {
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
      const dataUrl = await QRCode.toDataURL(qrPayload, {
        width: 280,
        margin: 2,
        color: {
          dark: "#090d16",
          light: "#ffffff",
        },
      });
      setQrDataUrl(dataUrl);
      setQrModalProfile(profile);
    } catch (err: any) {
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
        vpsConsoleEndRef.current?.scrollIntoView({ behavior: "smooth" });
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
      const toAdd = matched.filter((pkg) => !directProcessesList.includes(pkg));
      if (toAdd.length === 0) {
        showNotice(
          "info",
          matched.length > 0
            ? `Все найденные РУ-приложения (${matched.length} шт.) уже в списке мимо VPN`
            : "Популярные РУ-приложения среди установленных не найдены — выберите их вручную через «+ Выбрать приложение»"
        );
        return;
      }
      const nextDirect = [...directProcessesList, ...toAdd];
      const nextProxy = proxyProcessesList.filter((x) => !toAdd.includes(x));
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
    const trimmed = presetDraftName.trim();
    if (!trimmed) {
      setPresetNameError(true);
      showNotice("error", "Введите название предустановки");
      setTimeout(() => presetNameInputRef.current?.focus(), 20);
      return;
    }

    setPresetNameError(false);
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
          opacity: overlayMode ? 1 : windowOpacity / 100,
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
                    disabled={keyVerifyBusy}
                    className="flex-1 py-2 px-4 rounded-xl bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 disabled:opacity-60 text-xs font-bold text-white shadow-lg shadow-cyan-500/20 transition cursor-pointer keep-white"
                  >
                    {keyVerifyBusy ? "Проверка ключа..." : "Импортировать ключ"}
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
                        {(vpsCreds.ssh_private_key || "").trim() ? (
                          <div className="text-[10.5px] text-emerald-300 flex items-center gap-1.5">
                            <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                            <span className="truncate">
                              Ключ готов к установке{generatedSshKey?.fingerprint ? ` (${generatedSshKey.fingerprint})` : ""} — обязательно сохраните приватный файл!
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
                          placeholder={"-----BEGIN OPENSSH PRIVATE KEY-----\n...\n-----END OPENSSH PRIVATE KEY-----"}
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
          <div className="flex-1 flex flex-col overflow-hidden bg-[#0b101d]">
            <div className="px-4 py-2.5 bg-[#111827] border-b border-slate-800 flex items-center justify-between shrink-0">
              <div className="flex items-center gap-2 text-xs text-slate-300">
                <Terminal className="w-4 h-4 text-cyan-400" />
                <span>
                  Состояние ядра:{" "}
                  <b className={status.connected ? "text-emerald-400" : "text-slate-300"}>
                    {status.connected ? "Активно" : "Остановлено"}
                  </b>{" "}
                  {status.singbox_version ? `(${status.singbox_version})` : ""}
                  <span className="ml-2 text-[11px] text-slate-400">
                    • {status.logs.length} записей
                  </span>
                </span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={handleExportCoreLogs}
                  className="px-2.5 py-1 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/30 flex items-center gap-1 text-[11px] text-cyan-300 font-semibold transition cursor-pointer"
                >
                  <FileDown className="w-3.5 h-3.5" />
                  Экспорт
                </button>
                <button
                  type="button"
                  onClick={() => {
                    invoke("clear_core_logs").catch(() => {});
                  }}
                  className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-[11px] text-slate-300 hover:text-white transition cursor-pointer"
                >
                  Очистить
                </button>
              </div>
            </div>
            <div className="flex-1 overflow-y-auto font-mono text-[11px] text-slate-300 bg-[#070a12] p-3.5 space-y-1 select-text custom-scrollbar">
              {status.logs.length === 0 ? (
                <div className="text-slate-600">Логи пусты...</div>
              ) : (
                status.logs.map((line, idx) => (
                  <div key={idx} className="leading-relaxed break-all">
                    {line}
                  </div>
                ))
              )}
              <div ref={coreLogEndRef} />
            </div>
            <div className="px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] flex justify-end shrink-0">
              <button
                type="button"
                onClick={() => void closePopupWindow()}
                className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
              >
                Закрыть окно
              </button>
            </div>
          </div>
        )}

        {/* POPUP 4B: ТЕСТ СОЕДИНЕНИЯ, СКОРОСТЬ И ДИАГНОСТИКА */}
        {popupMode === "speedtest" && (
          <div className="flex-1 flex flex-col overflow-hidden bg-[#0b101d]">
            {/* Top Sub-Tab Switcher + Controls */}
            <div className="px-4 py-2.5 bg-[#111827] border-b border-slate-800 flex flex-wrap items-center justify-between gap-2 shrink-0">
              <div className="flex items-center gap-2.5 min-w-0">
                {/* Segmented Tab Switcher */}
                <div className="inline-flex p-0.5 rounded-xl bg-[#070a12] border border-slate-800 shrink-0">
                  <button
                    type="button"
                    onClick={() => setSpeedTestSubTab("test")}
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-bold flex items-center gap-1.5 transition cursor-pointer ${
                      speedTestSubTab === "test"
                        ? "bg-cyan-500/20 text-cyan-300 border border-cyan-500/40 shadow-sm"
                        : "text-slate-400 hover:text-slate-200 border border-transparent"
                    }`}
                  >
                    <Gauge className="w-3.5 h-3.5" />
                    Замер скорости
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setSpeedTestSubTab("analytics");
                      void loadTelemetryReport(true);
                    }}
                    className={`px-2.5 py-1 rounded-lg text-[11px] font-bold flex items-center gap-1.5 transition cursor-pointer ${
                      speedTestSubTab === "analytics"
                        ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40 shadow-sm"
                        : "text-slate-400 hover:text-slate-200 border border-transparent"
                    }`}
                  >
                    <BarChart3 className="w-3.5 h-3.5" />
                    Сравнение и история
                    {telemetryReport?.active_session && (
                      <span
                        className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse shadow-[0_0_6px_#34d399]"
                        title="Идёт пассивный сбор данных"
                      />
                    )}
                  </button>
                </div>

                <div className="flex items-center gap-2 min-w-0">
                  <span
                    className={`w-2 h-2 rounded-full shrink-0 ${
                      status.connected
                        ? "bg-emerald-400 shadow-[0_0_8px_#34d399]"
                        : "bg-slate-500"
                    }`}
                  />
                  <div className="min-w-0">
                    <div className="text-xs font-bold text-white truncate flex items-center gap-1.5">
                      <span className="truncate max-w-[160px]">
                        {status.connected
                          ? status.active_profile_name || "VPN подключён"
                          : "VPN отключён"}
                      </span>
                      {status.connected && status.active_protocol && (
                        <span className="px-1.5 py-0.5 rounded bg-cyan-500/15 border border-cyan-500/30 text-[9px] font-mono uppercase text-cyan-300 shrink-0">
                          {status.active_protocol}
                        </span>
                      )}
                    </div>
                    {speedTestSubTab === "test" && status.connected && (
                      <div className="flex items-center gap-1 mt-0.5">
                        <button
                          type="button"
                          disabled={speedTestRunning}
                          onClick={() => {
                            setSpeedTestUseVpn(true);
                            if (!speedTestRunning) void handleRunSpeedTest(true, true);
                          }}
                          className={`px-1.5 py-0.5 rounded text-[9px] font-semibold transition cursor-pointer ${
                            speedTestUseVpn
                              ? "bg-cyan-500/20 text-cyan-300 border border-cyan-500/40"
                              : "text-slate-400 hover:text-slate-200 border border-transparent"
                          }`}
                        >
                          Через VPN
                        </button>
                        <button
                          type="button"
                          disabled={speedTestRunning}
                          onClick={() => {
                            setSpeedTestUseVpn(false);
                            if (!speedTestRunning) void handleRunSpeedTest(true, false);
                          }}
                          className={`px-1.5 py-0.5 rounded text-[9px] font-semibold transition cursor-pointer ${
                            !speedTestUseVpn
                              ? "bg-amber-500/20 text-amber-300 border border-amber-500/40"
                              : "text-slate-400 hover:text-slate-200 border border-transparent"
                          }`}
                        >
                          Напрямую
                        </button>
                      </div>
                    )}
                  </div>
                </div>
              </div>

              {speedTestSubTab === "test" ? (
                <div className="flex items-center gap-1.5 shrink-0">
                  {speedTestRunning ? (
                    <button
                      type="button"
                      onClick={handleStopSpeedTest}
                      className="px-3 py-1.5 rounded-lg bg-rose-500/20 hover:bg-rose-500/30 border border-rose-500/40 text-xs font-bold text-rose-300 flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <Square className="w-3.5 h-3.5 fill-current" />
                      Остановить
                    </button>
                  ) : (
                    <>
                      <button
                        type="button"
                        onClick={() => void handleRunSpeedTest(false)}
                        className="px-3 py-1.5 rounded-lg bg-cyan-500/20 hover:bg-cyan-500/30 border border-cyan-500/40 text-xs font-bold text-cyan-300 flex items-center gap-1.5 cursor-pointer transition shadow-sm"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        Полный тест
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleRunSpeedTest(true)}
                        className="px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                        title="Быстрый замер пинга, джиттера, IP и доступности сервисов (без нагрузки на трафик)"
                      >
                        <RefreshCw className="w-3.5 h-3.5" />
                        Пинг
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    disabled={!speedTestData}
                    onClick={handleCopySpeedTestReport}
                    className="px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 disabled:opacity-40 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                    title="Скопировать отчёт в буфер обмена"
                  >
                    {speedTestCopied ? (
                      <Check className="w-3.5 h-3.5 text-emerald-400" />
                    ) : (
                      <Copy className="w-3.5 h-3.5" />
                    )}
                  </button>
                </div>
              ) : (
                <div className="flex items-center gap-1.5 flex-wrap min-w-0 max-w-full">
                  <button
                    type="button"
                    onClick={() => void handleTogglePassiveTelemetry()}
                    className={`px-2.5 py-1.5 rounded-lg border text-[11px] font-bold flex items-center gap-1.5 cursor-pointer transition ${
                      (telemetryReport?.enabled ?? true)
                        ? "bg-emerald-500/15 hover:bg-emerald-500/25 border-emerald-500/40 text-emerald-300"
                        : "bg-slate-800 hover:bg-slate-700 border-slate-700 text-slate-400"
                    }`}
                    title="Включить или приостановить автоматический фоновый сбор статистики по сессиям"
                  >
                    <Radio className="w-3.5 h-3.5" />
                    Пассивный сбор: {(telemetryReport?.enabled ?? true) ? "ВКЛ" : "ВЫКЛ"}
                  </button>
                  <button
                    type="button"
                    onClick={() => void loadTelemetryReport(true)}
                    className="px-2 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                    title="Обновить данные"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${telemetryLoading ? "animate-spin text-cyan-400" : ""}`} />
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleExportTelemetry("csv")}
                    className="px-2.5 py-1.5 rounded-lg bg-cyan-500/15 hover:bg-cyan-500/25 border border-cyan-500/40 text-[11px] font-bold text-cyan-300 flex items-center gap-1 cursor-pointer transition"
                    title="Сохранить сводку и историю в CSV-таблицу (открывается в Excel)"
                  >
                    <FileDown className="w-3.5 h-3.5" />
                    CSV
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleExportTelemetry("json")}
                    className="px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                    title="Сохранить сырые данные аналитики в JSON"
                  >
                    <FileCode className="w-3.5 h-3.5" />
                    JSON
                  </button>
                  <button
                    type="button"
                    disabled={!telemetryReport || telemetryReport.summaries.length === 0}
                    onClick={() => void handleCopyTelemetryComparison()}
                    className="px-2 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 border border-slate-700 disabled:opacity-40 text-[11px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer transition"
                    title="Скопировать сравнительную сводку протоколов"
                  >
                    {telemetryCopied ? (
                      <Check className="w-3.5 h-3.5 text-emerald-400" />
                    ) : (
                      <Copy className="w-3.5 h-3.5" />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleClearTelemetry()}
                    className={`px-2 py-1.5 rounded-lg border text-[11px] font-semibold flex items-center gap-1 cursor-pointer transition ${
                      telemetryClearConfirm
                        ? "bg-rose-500/25 border-rose-500/50 text-rose-200"
                        : "bg-slate-800 hover:bg-slate-700 border-slate-700 text-rose-300"
                    }`}
                    title="Очистить накопленную историю телеметрии и тестов"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    {telemetryClearConfirm ? "Точно?" : ""}
                  </button>
                </div>
              )}
            </div>

            {/* Body */}
            {speedTestSubTab === "test" ? (
              <div className="flex-1 overflow-y-auto p-3.5 space-y-3 custom-scrollbar">
                {/* Progress Indicator */}
                {(speedTestRunning || (speedTestData && speedTestData.progress_pct > 0 && speedTestData.phase !== "idle")) && (
                  <div className="p-2.5 rounded-xl bg-[#070a12] border border-slate-800/80 space-y-1.5">
                    <div className="flex items-center justify-between text-[11px]">
                      <span className="font-semibold text-slate-200 flex items-center gap-1.5">
                        {speedTestRunning && <RefreshCw className="w-3 h-3 animate-spin text-cyan-400" />}
                        {speedTestData?.phase === "ping"
                          ? "Замер пинга, джиттера и потерь пакетов..."
                          : speedTestData?.phase === "download"
                          ? "Тест скорости скачивания (Download)..."
                          : speedTestData?.phase === "upload"
                          ? "Тест скорости отдачи (Upload)..."
                          : speedTestData?.phase === "diagnostics"
                          ? "Проверка IP, геолокации, IPv6 и сервисов..."
                          : speedTestData?.phase === "cancelled"
                          ? "Тест остановлен пользователем"
                          : "Тест завершён"}
                      </span>
                      <span className="font-mono text-cyan-300 font-bold">
                        {speedTestData?.progress_pct ?? 0}%
                        {speedTestData?.elapsed_ms ? ` · ${(speedTestData.elapsed_ms / 1000).toFixed(1)}с` : ""}
                      </span>
                    </div>
                    <div className="w-full h-1.5 rounded-full bg-slate-800 overflow-hidden">
                      <div
                        className="h-full rounded-full bg-cyan-500 transition-all duration-200"
                        style={{ width: `${speedTestData?.progress_pct ?? 0}%` }}
                      />
                    </div>
                  </div>
                )}

                {speedTestError && (
                  <div className="p-2.5 rounded-xl bg-rose-500/15 border border-rose-500/40 text-xs text-rose-300 flex items-center gap-2">
                    <AlertTriangle className="w-4 h-4 shrink-0" />
                    <span>{speedTestError}</span>
                  </div>
                )}

                {/* Primary 3 Cards: Download, Upload, Ping/Jitter */}
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                  {/* DOWNLOAD CARD */}
                  <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 flex flex-col justify-between space-y-2">
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
                        <Download className="w-3.5 h-3.5 text-emerald-400" />
                        Скачивание
                      </span>
                      {speedTestData && speedTestData.download_bytes > 0 && (
                        <span className="text-[10px] font-mono text-slate-400">
                          {(speedTestData.download_bytes / (1024 * 1024)).toFixed(1)} МБ
                        </span>
                      )}
                    </div>
                    <div className="flex items-baseline gap-1.5">
                      <span className="text-2xl font-extrabold font-mono text-white">
                        {speedTestData?.phase === "download"
                          ? (speedTestData.download_current_mbps ?? 0).toFixed(1)
                          : speedTestData?.download_avg_mbps != null
                          ? speedTestData.download_avg_mbps.toFixed(1)
                          : "—"}
                      </span>
                      <span className="text-[10px] font-semibold text-slate-400">Мбит/с</span>
                    </div>
                    {/* Sparkline */}
                    <div className="h-7 flex items-end gap-0.5 px-0.5 rounded bg-[#070a12]/70 p-1">
                      {(() => {
                        const samples = speedTestData?.download_samples_mbps || [];
                        if (samples.length === 0) {
                          return <span className="text-[9px] text-slate-500 m-auto">Нажмите «Полный тест»</span>;
                        }
                        const peak = Math.max(...samples, 1);
                        return samples.slice(-20).map((v, i) => (
                          <div
                            key={i}
                            className="flex-1 rounded-t bg-emerald-400/80 transition-all"
                            style={{ height: `${Math.max(12, Math.round((v / peak) * 100))}%` }}
                            title={`${v.toFixed(1)} Мбит/с`}
                          />
                        ));
                      })()}
                    </div>
                    <div className="grid grid-cols-2 gap-1.5 pt-1 border-t border-slate-800/80 text-[10px]">
                      <div>
                        <span className="text-slate-400">Мин: </span>
                        <span className="font-mono font-bold text-slate-200">
                          {speedTestData?.download_min_mbps != null
                            ? `${speedTestData.download_min_mbps.toFixed(1)}`
                            : "—"}
                        </span>
                      </div>
                      <div className="text-right">
                        <span className="text-slate-400">Макс: </span>
                        <span className="font-mono font-bold text-emerald-300">
                          {speedTestData?.download_max_mbps != null
                            ? `${speedTestData.download_max_mbps.toFixed(1)}`
                            : "—"}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* UPLOAD CARD */}
                  <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 flex flex-col justify-between space-y-2">
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
                        <Upload className="w-3.5 h-3.5 text-cyan-400" />
                        Отдача
                      </span>
                      {speedTestData && speedTestData.upload_bytes > 0 && (
                        <span className="text-[10px] font-mono text-slate-400">
                          {(speedTestData.upload_bytes / (1024 * 1024)).toFixed(1)} МБ
                        </span>
                      )}
                    </div>
                    <div className="flex items-baseline gap-1.5">
                      <span className="text-2xl font-extrabold font-mono text-white">
                        {speedTestData?.phase === "upload"
                          ? (speedTestData.upload_current_mbps ?? 0).toFixed(1)
                          : speedTestData?.upload_avg_mbps != null
                          ? speedTestData.upload_avg_mbps.toFixed(1)
                          : "—"}
                      </span>
                      <span className="text-[10px] font-semibold text-slate-400">Мбит/с</span>
                    </div>
                    {/* Sparkline */}
                    <div className="h-7 flex items-end gap-0.5 px-0.5 rounded bg-[#070a12]/70 p-1">
                      {(() => {
                        const samples = speedTestData?.upload_samples_mbps || [];
                        if (samples.length === 0) {
                          return <span className="text-[9px] text-slate-500 m-auto">Ожидание теста</span>;
                        }
                        const peak = Math.max(...samples, 1);
                        return samples.slice(-20).map((v, i) => (
                          <div
                            key={i}
                            className="flex-1 rounded-t bg-cyan-400/80 transition-all"
                            style={{ height: `${Math.max(12, Math.round((v / peak) * 100))}%` }}
                            title={`${v.toFixed(1)} Мбит/с`}
                          />
                        ));
                      })()}
                    </div>
                    <div className="grid grid-cols-2 gap-1.5 pt-1 border-t border-slate-800/80 text-[10px]">
                      <div>
                        <span className="text-slate-400">Мин: </span>
                        <span className="font-mono font-bold text-slate-200">
                          {speedTestData?.upload_min_mbps != null
                            ? `${speedTestData.upload_min_mbps.toFixed(1)}`
                            : "—"}
                        </span>
                      </div>
                      <div className="text-right">
                        <span className="text-slate-400">Макс: </span>
                        <span className="font-mono font-bold text-cyan-300">
                          {speedTestData?.upload_max_mbps != null
                            ? `${speedTestData.upload_max_mbps.toFixed(1)}`
                            : "—"}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* PING, JITTER & LOSS CARD */}
                  <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 flex flex-col justify-between space-y-2">
                    <div className="flex items-center justify-between">
                      <span className="text-[11px] font-bold uppercase tracking-wider text-slate-400 flex items-center gap-1.5">
                        <Activity className="w-3.5 h-3.5 text-amber-400" />
                        Пинг
                      </span>
                      {speedTestData?.packet_loss_pct != null && (
                        <span
                          className={`text-[10px] font-mono font-bold px-1.5 py-0.5 rounded ${
                            speedTestData.packet_loss_pct === 0
                              ? "bg-emerald-500/15 text-emerald-300"
                              : "bg-rose-500/20 text-rose-300"
                          }`}
                        >
                          Потери {speedTestData.packet_loss_pct}%
                        </span>
                      )}
                    </div>
                    <div className="flex items-baseline gap-1.5">
                      <span className="text-2xl font-extrabold font-mono text-white">
                        {speedTestData?.ping_avg_ms != null
                          ? Math.round(speedTestData.ping_avg_ms)
                          : "—"}
                      </span>
                      <span className="text-[10px] font-semibold text-slate-400">мс (сред)</span>
                    </div>
                    {/* Ping Probes Bar Chart */}
                    <div className="h-7 flex items-end gap-1 rounded bg-[#070a12]/70 p-1">
                      {(() => {
                        const samples = speedTestData?.ping_samples_ms || [];
                        if (samples.length === 0) {
                          return <span className="text-[9px] text-slate-500 m-auto">10 замеров RTT</span>;
                        }
                        const peak = Math.max(...samples, 20);
                        return samples.map((v, i) => (
                          <div
                            key={i}
                            className={`flex-1 rounded-t transition-all ${
                              v < 80
                                ? "bg-emerald-400/80"
                                : v < 180
                                ? "bg-amber-400/80"
                                : "bg-rose-400/80"
                            }`}
                            style={{ height: `${Math.max(16, Math.round((v / peak) * 100))}%` }}
                            title={`#${i + 1}: ${v.toFixed(1)} мс`}
                          />
                        ));
                      })()}
                    </div>
                    <div className="grid grid-cols-3 gap-1 pt-1 border-t border-slate-800/80 text-[10px]">
                      <div>
                        <span className="text-slate-400">Мин: </span>
                        <span className="font-mono font-bold text-emerald-300">
                          {speedTestData?.ping_min_ms != null ? `${Math.round(speedTestData.ping_min_ms)}` : "—"}
                        </span>
                      </div>
                      <div className="text-center">
                        <span className="text-slate-400">Макс: </span>
                        <span className="font-mono font-bold text-amber-300">
                          {speedTestData?.ping_max_ms != null ? `${Math.round(speedTestData.ping_max_ms)}` : "—"}
                        </span>
                      </div>
                      <div className="text-right">
                        <span className="text-slate-400">Джит: </span>
                        <span className="font-mono font-bold text-slate-200">
                          {speedTestData?.jitter_ms != null ? `${speedTestData.jitter_ms.toFixed(1)}` : "—"}
                        </span>
                      </div>
                    </div>
                  </div>
                </div>

                {/* Useful Diagnostics Grid */}
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {/* External IP, Geo, VPS RTT, IPv6 Leak Check */}
                  <div className="p-3.5 rounded-2xl bg-[#111827] border border-slate-800 space-y-2.5">
                    <div className="flex items-center justify-between border-b border-slate-800/80 pb-2">
                      <h4 className="text-xs font-bold text-white flex items-center gap-1.5">
                        <MapPin className="w-3.5 h-3.5 text-cyan-400" />
                        Внешний IP, Маршрут и Утечки
                      </h4>
                      {speedTestData?.colo && (
                        <span className="text-[10px] px-2 py-0.5 rounded-full bg-cyan-500/15 border border-cyan-500/30 text-cyan-300 font-mono font-bold">
                          CF {speedTestData.colo}
                        </span>
                      )}
                    </div>

                    <div className="space-y-1.5 text-[11px]">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Внешний IP:</span>
                        <span className="font-mono font-bold text-white select-text">
                          {speedTestData?.external_ip || "—"}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Локация:</span>
                        <span className="font-semibold text-slate-200 text-right truncate">
                          {speedTestData?.country
                            ? `${speedTestData.country}${speedTestData.city ? `, ${speedTestData.city}` : ""}`
                            : "—"}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Провайдер / ASN:</span>
                        <span className="font-medium text-slate-300 text-right truncate max-w-[200px]" title={speedTestData?.isp || ""}>
                          {speedTestData?.isp || "—"}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Пинг до узла VPS:</span>
                        <span className="font-mono font-bold text-cyan-300">
                          {speedTestData?.vps_rtt_ms != null ? `${speedTestData.vps_rtt_ms} мс` : "—"}
                        </span>
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Проверка утечки IPv6:</span>
                        {speedTestData?.ipv6_reachable == null ? (
                          <span className="text-slate-400 font-mono">—</span>
                        ) : speedTestData.ipv6_reachable ? (
                          <span className="text-amber-300 font-semibold">Обнаружен IPv6</span>
                        ) : (
                          <span className="text-emerald-300 font-semibold flex items-center gap-1">
                            <ShieldCheck className="w-3.5 h-3.5" />
                            Защищён (нет утечки)
                          </span>
                        )}
                      </div>
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-slate-400">Маршрут теста:</span>
                        <span className="font-semibold text-slate-200">
                          {speedTestData?.route_used === "vpn_tunnel"
                            ? "Через VPN-туннель (SOCKS)"
                            : speedTestData?.route_used === "system_tun"
                            ? "Через системный TUN"
                            : "Прямой канал (без VPN)"}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* Popular Services Latency Matrix */}
                  <div className="p-3.5 rounded-2xl bg-[#111827] border border-slate-800 space-y-2.5">
                    <div className="flex items-center justify-between border-b border-slate-800/80 pb-2">
                      <h4 className="text-xs font-bold text-white flex items-center gap-1.5">
                        <Globe className="w-3.5 h-3.5 text-cyan-400" />
                        Доступность сервисов и задержка
                      </h4>
                      <span className="text-[10px] text-slate-400">HTTPS RTT</span>
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                      {(!speedTestData || speedTestData.services.length === 0) ? (
                        ["Cloudflare", "YouTube", "Google", "GitHub", "Discord", "Telegram"].map((name) => (
                          <div
                            key={name}
                            className="px-2.5 py-2 rounded-xl bg-[#070a12]/70 border border-slate-800/70 flex items-center justify-between text-[11px]"
                          >
                            <span className="text-slate-300 font-medium">{name}</span>
                            <span className="font-mono text-slate-500">—</span>
                          </div>
                        ))
                      ) : (
                        speedTestData.services.map((svc) => (
                          <div
                            key={svc.name}
                            className="px-2.5 py-2 rounded-xl bg-[#070a12]/80 border border-slate-800/80 flex items-center justify-between text-[11px]"
                            title={svc.error || `${svc.host}:${svc.port}`}
                          >
                            <span className="text-slate-200 font-semibold flex items-center gap-1.5 truncate">
                              <span
                                className={`w-2 h-2 rounded-full shrink-0 ${
                                  svc.reachable
                                    ? "bg-emerald-400 shadow-[0_0_6px_#34d399]"
                                    : "bg-rose-400 shadow-[0_0_6px_#f87171]"
                                }`}
                              />
                              <span className="truncate">{svc.name}</span>
                            </span>
                            <span
                              className={`font-mono font-bold shrink-0 ml-1 ${
                                !svc.reachable
                                  ? "text-rose-400"
                                  : (svc.latency_ms ?? 0) < 100
                                  ? "text-emerald-300"
                                  : (svc.latency_ms ?? 0) < 220
                                  ? "text-amber-300"
                                  : "text-rose-300"
                              }`}
                            >
                              {svc.reachable ? `${svc.latency_ms ?? 0} мс` : "Сбой"}
                            </span>
                          </div>
                        ))
                      )}
                    </div>
                  </div>
                </div>
              </div>
            ) : (
              <div className="flex-1 overflow-y-auto p-3.5 space-y-3 custom-scrollbar">
                {telemetryExportMsg && (
                  <div className="px-3 py-2 rounded-xl bg-cyan-500/15 border border-cyan-500/40 text-[11px] text-cyan-200 flex items-center justify-between gap-2">
                    <span className="truncate">{telemetryExportMsg}</span>
                    <button
                      type="button"
                      onClick={() => setTelemetryExportMsg(null)}
                      className="text-cyan-300 hover:text-white cursor-pointer"
                    >
                      <X className="w-3.5 h-3.5" />
                    </button>
                  </div>
                )}

                {/* Active Session Banner */}
                {telemetryReport?.active_session ? (
                  <div className="p-3 rounded-2xl bg-gradient-to-r from-emerald-500/10 via-cyan-500/10 to-slate-900 border border-emerald-500/35 flex flex-wrap items-center justify-between gap-3">
                    <div className="space-y-0.5 min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse shadow-[0_0_8px_#34d399]" />
                        <span className="text-xs font-bold text-white truncate">
                          Активная сессия: {telemetryReport.active_session.profile_name}
                        </span>
                        <span className="px-1.5 py-0.5 rounded bg-cyan-500/15 border border-cyan-500/30 text-[9px] font-mono uppercase text-cyan-300">
                          {telemetryReport.active_session.protocol}
                          {telemetryReport.active_session.mimic_mode
                            ? ` · ${telemetryReport.active_session.mimic_mode}`
                            : ""}
                        </span>
                      </div>
                      <div className="text-[10px] text-slate-300 flex flex-wrap items-center gap-x-3 gap-y-0.5 font-mono">
                        <span>
                          Онлайн: {formatTelemetryDuration(telemetryReport.active_session.duration_secs)}
                        </span>
                        <span>
                          HS:{" "}
                          {telemetryReport.active_session.handshake_ms != null
                            ? `${telemetryReport.active_session.handshake_ms} мс`
                            : "—"}
                        </span>
                        <span>
                          Трафик: ↓{formatBytes(telemetryReport.active_session.down_bytes)} / ↑
                          {formatBytes(telemetryReport.active_session.up_bytes)}
                        </span>
                        {telemetryReport.active_session.enigma_handshakes != null && (
                          <span className="text-amber-300">
                            Enigma HS: {telemetryReport.active_session.enigma_handshakes} · Decoys:{" "}
                            {telemetryReport.active_session.enigma_decoys ?? 0}
                          </span>
                        )}
                      </div>
                    </div>
                    <div className="flex items-center gap-3 text-[11px] font-mono shrink-0">
                      <div className="px-2.5 py-1.5 rounded-xl bg-[#070a12]/80 border border-slate-800 text-right">
                        <div className="text-[9px] text-slate-400 uppercase">Пик ↓ / ↑</div>
                        <div className="font-bold text-emerald-300">
                          {formatBpsToMbps(telemetryReport.active_session.peak_down_bps)} /{" "}
                          {formatBpsToMbps(telemetryReport.active_session.peak_up_bps)} Мбит/с
                        </div>
                      </div>
                      <div className="px-2.5 py-1.5 rounded-xl bg-[#070a12]/80 border border-slate-800 text-right">
                        <div className="text-[9px] text-slate-400 uppercase">Пассивный пинг</div>
                        <div className="font-bold text-cyan-300">
                          {telemetryReport.active_session.ping_avg_ms != null
                            ? `${Math.round(telemetryReport.active_session.ping_avg_ms)} мс`
                            : "…"}{" "}
                          <span className="text-[9px] text-slate-400 font-normal">
                            ({telemetryReport.active_session.probes_ok} ок /{" "}
                            {telemetryReport.active_session.probes_fail} сбой)
                          </span>
                        </div>
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="px-3 py-2 rounded-xl bg-[#111827] border border-slate-800 text-[11px] text-slate-400 flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2">
                      <Clock className="w-3.5 h-3.5 text-slate-500" />
                      {(telemetryReport?.enabled ?? true)
                        ? "Пассивный сбор включён — подключитесь к любому протоколу, статистика начнёт записываться автоматически (пинг ~100 байт каждые 20 с)."
                        : "Пассивный сбор приостановлен — включите его кнопкой выше для фонового накопления статистики."}
                    </span>
                  </div>
                )}

                {/* 1. Protocol Comparison Summary Table */}
                <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 space-y-2.5">
                  <div className="flex items-center justify-between border-b border-slate-800/80 pb-2">
                    <h4 className="text-xs font-bold text-white flex items-center gap-1.5">
                      <BarChart3 className="w-3.5 h-3.5 text-cyan-400" />
                      Сводное сравнение протоколов
                    </h4>
                    <span className="text-[10px] text-slate-400">
                      Протоколов: {telemetryReport?.summaries.length ?? 0}
                    </span>
                  </div>

                  {!telemetryReport || telemetryReport.summaries.length === 0 ? (
                    <div className="py-5 text-center text-xs text-slate-500">
                      Пока нет накопленных данных. Поработайте через VPN несколько минут или запустите тест скорости.
                    </div>
                  ) : (
                    <div className="overflow-x-auto custom-scrollbar">
                      <table className="w-full text-left border-collapse text-[11px]">
                        <thead>
                          <tr className="border-b border-slate-800 text-[10px] uppercase tracking-wider text-slate-400">
                            <th className="py-1.5 pr-2 font-semibold">Протокол</th>
                            <th className="py-1.5 px-2 font-semibold">Сессии / Время</th>
                            <th className="py-1.5 px-2 font-semibold">Рукопожатие</th>
                            <th className="py-1.5 px-2 font-semibold">В работе ↓ / ↑ (Пик)</th>
                            <th className="py-1.5 px-2 font-semibold">Пинг / P95 / Джит</th>
                            <th className="py-1.5 px-2 font-semibold">Потери / Завис.</th>
                            <th className="py-1.5 pl-2 font-semibold text-right">Speedtest ↓ / ↑</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-800/60 font-mono">
                          {telemetryReport.summaries.map((s) => (
                            <tr key={s.protocol} className="hover:bg-slate-800/30 transition">
                              <td className="py-2 pr-2 font-sans font-bold text-white uppercase">
                                <span
                                  className={`px-1.5 py-0.5 rounded text-[10px] border ${
                                    s.protocol === "veil"
                                      ? "bg-emerald-500/15 border-emerald-400/50 text-emerald-300"
                                      : s.protocol === "obscure"
                                      ? "bg-purple-500/15 border-purple-400/50 text-purple-300"
                                      : isHydraProtocol(s.protocol)
                                      ? "bg-sky-500/15 border-sky-400/45 text-sky-300"
                                      : s.protocol === "vless"
                                      ? "bg-cyan-500/15 border-cyan-500/40 text-cyan-300"
                                      : s.protocol === "amneziawg"
                                      ? "bg-emerald-500/15 border-emerald-500/40 text-emerald-300"
                                      : "bg-slate-800 border-slate-700 text-slate-200"
                                  }`}
                                >
                                  {s.protocol}
                                </span>
                              </td>
                              <td className="py-2 px-2 text-slate-200">
                                <div>{s.sessions_count} шт</div>
                                <div className="text-[10px] text-slate-400">
                                  {formatTelemetryDuration(s.total_duration_secs)}
                                </div>
                              </td>
                              <td className="py-2 px-2">
                                <div className="text-emerald-300">
                                  {s.handshake_success_pct != null
                                    ? `${s.handshake_success_pct.toFixed(0)}%`
                                    : "—"}
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  {s.avg_handshake_ms != null ? `${s.avg_handshake_ms} мс` : "—"}
                                </div>
                              </td>
                              <td className="py-2 px-2">
                                <div className="text-white font-semibold">
                                  {s.avg_active_down_mbps != null
                                    ? s.avg_active_down_mbps.toFixed(1)
                                    : "—"}{" "}
                                  /{" "}
                                  {s.avg_active_up_mbps != null
                                    ? s.avg_active_up_mbps.toFixed(1)
                                    : "—"}{" "}
                                  <span className="text-[9px] text-slate-400 font-normal">Мбит</span>
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  Пик{" "}
                                  {s.peak_down_mbps != null ? s.peak_down_mbps.toFixed(1) : "—"} /{" "}
                                  {s.peak_up_mbps != null ? s.peak_up_mbps.toFixed(1) : "—"}
                                </div>
                              </td>
                              <td className="py-2 px-2">
                                <div className="text-cyan-300">
                                  {s.avg_ping_ms != null ? `${Math.round(s.avg_ping_ms)} мс` : "—"}
                                  {s.p95_ping_ms != null && (
                                    <span className="text-[10px] text-slate-400">
                                      {" "}
                                      (P95 {s.p95_ping_ms})
                                    </span>
                                  )}
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  джит{" "}
                                  {s.avg_jitter_ms != null
                                    ? `${s.avg_jitter_ms.toFixed(1)} мс`
                                    : "—"}
                                </div>
                              </td>
                              <td className="py-2 px-2">
                                <div
                                  className={
                                    (s.packet_loss_pct ?? 0) > 2
                                      ? "text-rose-300"
                                      : "text-emerald-300"
                                  }
                                >
                                  {s.packet_loss_pct != null
                                    ? `${s.packet_loss_pct.toFixed(1)}%`
                                    : "—"}
                                </div>
                                <div
                                  className={`text-[10px] ${
                                    s.stalls_total > 0 ? "text-amber-300" : "text-slate-400"
                                  }`}
                                >
                                  завис: {s.stalls_total}
                                </div>
                              </td>
                              <td className="py-2 pl-2 text-right">
                                <div className="text-emerald-300 font-semibold">
                                  {s.speedtest_avg_down_mbps != null
                                    ? `${s.speedtest_avg_down_mbps.toFixed(1)}`
                                    : "—"}{" "}
                                  /{" "}
                                  {s.speedtest_avg_up_mbps != null
                                    ? `${s.speedtest_avg_up_mbps.toFixed(1)}`
                                    : "—"}
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  замеров: {s.speedtest_count}
                                </div>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>

                {/* 2. Session History (Passive Tracking) */}
                <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 space-y-2.5">
                  <div className="flex items-center justify-between border-b border-slate-800/80 pb-2">
                    <h4 className="text-xs font-bold text-white flex items-center gap-1.5">
                      <Activity className="w-3.5 h-3.5 text-emerald-400" />
                      История сессий (пассивный сбор)
                    </h4>
                    <span className="text-[10px] text-slate-400">
                      Записей: {telemetryReport?.sessions.length ?? 0}
                    </span>
                  </div>

                  {(() => {
                    const active = telemetryReport?.active_session;
                    const stored = (telemetryReport?.sessions || []).filter(
                      (s) => !active || s.id !== active.id
                    );
                    const allSessions = active ? [active, ...stored] : stored;
                    if (allSessions.length === 0) {
                      return (
                        <div className="py-4 text-center text-xs text-slate-500">
                          Завершённых или активных сессий пока нет.
                        </div>
                      );
                    }
                    return (
                      <div className="space-y-1.5 max-h-56 overflow-y-auto custom-scrollbar pr-1">
                        {allSessions.slice(0, 40).map((sess) => (
                          <div
                            key={sess.id}
                            className="p-2.5 rounded-xl bg-[#070a12]/80 border border-slate-800/80 flex flex-wrap items-center justify-between gap-2 text-[11px]"
                          >
                            <div className="min-w-0 space-y-0.5">
                              <div className="flex items-center gap-1.5 flex-wrap">
                                {sess.disconnect_reason === "active" && (
                                  <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
                                )}
                                <span className="font-bold text-white truncate max-w-[180px]">
                                  {sess.profile_name}
                                </span>
                                <span className="px-1.5 py-0.5 rounded bg-slate-800 border border-slate-700 text-[9px] font-mono uppercase text-cyan-300">
                                  {sess.protocol}
                                  {sess.mimic_mode ? ` · ${sess.mimic_mode}` : ""}
                                </span>
                                <span className="text-[10px] text-slate-400 font-mono">
                                  {formatTelemetryTime(sess.started_at)}
                                </span>
                              </div>
                              <div className="text-[10px] text-slate-400 font-mono flex flex-wrap items-center gap-x-2.5 gap-y-0.5">
                                <span>Длит: {formatTelemetryDuration(sess.duration_secs)}</span>
                                <span>
                                  HS: {sess.handshake_ok ? "ОК" : "Сбой"}
                                  {sess.handshake_ms != null ? ` (${sess.handshake_ms} мс)` : ""}
                                </span>
                                <span>
                                  Трафик: ↓{formatBytes(sess.down_bytes)} / ↑
                                  {formatBytes(sess.up_bytes)}
                                </span>
                                {sess.enigma_handshakes != null && (
                                  <span className="text-amber-300/90">
                                    Enigma HS:{sess.enigma_handshakes} Dec:{sess.enigma_decoys ?? 0}
                                  </span>
                                )}
                                <span className="text-slate-500">[{sess.disconnect_reason}]</span>
                              </div>
                            </div>
                            <div className="text-right font-mono text-[10px] shrink-0 space-y-0.5">
                              <div className="text-emerald-300 font-semibold">
                                Актив ↓{formatBpsToMbps(sess.avg_active_down_bps)} / ↑
                                {formatBpsToMbps(sess.avg_active_up_bps)} Мбит
                                <span className="text-slate-400 font-normal">
                                  {" "}
                                  (пик {formatBpsToMbps(sess.peak_down_bps)})
                                </span>
                              </div>
                              <div className="text-slate-300">
                                Пинг{" "}
                                {sess.ping_avg_ms != null
                                  ? `${Math.round(sess.ping_avg_ms)} мс (${
                                      sess.ping_min_ms ?? "—"
                                    }–${sess.ping_max_ms ?? "—"})`
                                  : "—"}{" "}
                                · пробы {sess.probes_ok}/{sess.probes_ok + sess.probes_fail}
                                {sess.stalls_count > 0 && (
                                  <span className="text-amber-300">
                                    {" "}
                                    · завис:{sess.stalls_count}
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>
                        ))}
                      </div>
                    );
                  })()}
                </div>

                {/* 3. Manual Speedtest History */}
                <div className="p-3 rounded-2xl bg-[#111827] border border-slate-800 space-y-2.5">
                  <div className="flex items-center justify-between border-b border-slate-800/80 pb-2">
                    <h4 className="text-xs font-bold text-white flex items-center gap-1.5">
                      <Zap className="w-3.5 h-3.5 text-amber-400" />
                      История замеров Speedtest
                    </h4>
                    <span className="text-[10px] text-slate-400">
                      Замеров: {telemetryReport?.speedtests.length ?? 0}
                    </span>
                  </div>

                  {!telemetryReport || telemetryReport.speedtests.length === 0 ? (
                    <div className="py-4 text-center text-xs text-slate-500">
                      Запустите «Полный тест» или «Пинг» во вкладке «Замер скорости», и результат сохранится сюда автоматически.
                    </div>
                  ) : (
                    <div className="space-y-1.5 max-h-52 overflow-y-auto custom-scrollbar pr-1">
                      {telemetryReport.speedtests.slice(0, 40).map((st) => (
                        <div
                          key={st.id}
                          className="p-2.5 rounded-xl bg-[#070a12]/80 border border-slate-800/80 flex flex-wrap items-center justify-between gap-2 text-[11px]"
                        >
                          <div className="min-w-0 space-y-0.5">
                            <div className="flex items-center gap-1.5 flex-wrap">
                              <span className="font-bold text-white truncate max-w-[180px]">
                                {st.profile_name}
                              </span>
                              <span className="px-1.5 py-0.5 rounded bg-slate-800 border border-slate-700 text-[9px] font-mono uppercase text-cyan-300">
                                {st.protocol}
                              </span>
                              <span
                                className={`px-1.5 py-0.5 rounded text-[9px] font-semibold ${
                                  st.quick_only
                                    ? "bg-slate-800 text-slate-300"
                                    : "bg-cyan-500/15 text-cyan-300"
                                }`}
                              >
                                {st.quick_only ? "Пинг" : "Полный тест"}
                              </span>
                              <span className="text-[10px] text-slate-400 font-mono">
                                {formatTelemetryTime(st.timestamp)}
                              </span>
                            </div>
                            <div className="text-[10px] text-slate-400 font-mono flex flex-wrap items-center gap-x-2.5">
                              <span>
                                Маршрут:{" "}
                                {st.route_used === "vpn_tunnel"
                                  ? "VPN SOCKS"
                                  : st.route_used === "system_tun"
                                  ? "VPN TUN"
                                  : "Напрямую"}
                              </span>
                              {st.colo && <span>CF {st.colo}</span>}
                              {st.vps_rtt_ms != null && <span>VPS {st.vps_rtt_ms} мс</span>}
                            </div>
                          </div>
                          <div className="text-right font-mono text-[10px] shrink-0 space-y-0.5">
                            <div className="text-emerald-300 font-bold">
                              {st.download_avg_mbps != null
                                ? `↓ ${st.download_avg_mbps.toFixed(1)} (макс ${
                                    st.download_max_mbps?.toFixed(1) ?? "—"
                                  })`
                                : "↓ —"}{" "}
                              ·{" "}
                              {st.upload_avg_mbps != null
                                ? `↑ ${st.upload_avg_mbps.toFixed(1)} Мбит`
                                : "↑ —"}
                            </div>
                            <div className="text-slate-300">
                              Пинг{" "}
                              {st.ping_avg_ms != null ? `${Math.round(st.ping_avg_ms)} мс` : "—"}{" "}
                              | Джит{" "}
                              {st.jitter_ms != null ? `${st.jitter_ms.toFixed(1)} мс` : "—"} |
                              Потери {st.packet_loss_pct != null ? `${st.packet_loss_pct}%` : "—"}
                            </div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            )}

            {/* Footer */}
            <div className="px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] flex items-center justify-between shrink-0">
              <span className="text-[10px] text-slate-400">
                {speedTestSubTab === "test"
                  ? "Потоковый тест через Cloudflare CDN с замером мин/сред/макс в реальном времени"
                  : "Пассивная телеметрия хранится локально на ПК (до 200 сессий и 200 замеров)"}
              </span>
              <button
                type="button"
                onClick={() => void closePopupWindow()}
                className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
              >
                Закрыть окно
              </button>
            </div>
          </div>
        )}

        {/* POPUP 5: QR-КОД И ПОДКЛЮЧЕНИЕ СМАРТФОНА */}
        {popupMode === "qr" && (
          <div className="flex-1 flex flex-col overflow-hidden">
            {!qrModalProfile ? (
              <div className="flex-1 flex items-center justify-center p-6 text-xs text-slate-400">
                Загрузка QR-кода конфигурации...
              </div>
            ) : (
              <div className="flex-1 overflow-y-auto p-4 space-y-3.5 custom-scrollbar">
                <div className="flex items-center justify-between border-b border-slate-800 pb-3">
                  <div>
                    <h3 className="text-sm font-bold text-white flex items-center gap-2">
                      <Smartphone className="w-4 h-4 text-cyan-400 shrink-0" />
                      <span>Подключение смартфона: {qrModalProfile.name}</span>
                    </h3>
                    <p className="text-xs text-slate-400 mt-0.5">
                      Сервер: {formatHostPort(qrModalProfile.server, qrModalProfile.port)} (
                      {getProtocolMeta(qrModalProfile.protocol, qrModalProfile.awg_version).label})
                    </p>
                  </div>
                </div>

                {profiles.some(
                  (p) =>
                    p.server === qrModalProfile.server &&
                    p.protocol !== qrModalProfile.protocol
                ) && (
                  <div className="flex flex-wrap items-center justify-between p-2.5 rounded-xl bg-[#0b101d] border border-purple-500/30 gap-2">
                    <span className="text-xs text-slate-300">
                      Другие протоколы для этого сервера:
                    </span>
                    <div className="flex items-center gap-1.5 flex-wrap">
                      {profiles
                        .filter(
                          (p) =>
                            p.server === qrModalProfile.server &&
                            p.protocol !== qrModalProfile.protocol
                        )
                        .map((alt) => (
                          <button
                            key={alt.id}
                            type="button"
                            onClick={() => loadQrForProfile(alt)}
                            className="px-2.5 py-1 rounded-lg bg-purple-600/30 hover:bg-purple-600/50 border border-purple-500/40 text-xs font-semibold text-purple-200 cursor-pointer"
                          >
                            {getProtocolMeta(alt.protocol, alt.awg_version).label}
                          </button>
                        ))}
                    </div>
                  </div>
                )}

                <div className="flex flex-col items-center justify-center py-1">
                  <div className="p-3 bg-white rounded-2xl shadow-xl">
                    <img
                      src={qrDataUrl}
                      alt="VPN QR Code"
                      className="w-48 h-48 block"
                    />
                  </div>
                </div>

                <div
                  className={`grid ${
                    qrModalProfile.protocol === "amneziawg" ||
                    qrModalProfile.protocol === "awg2" ||
                    qrModalProfile.protocol === "wireguard" ||
                    isEnigmaKeybookProtocol(qrModalProfile.protocol)
                      ? "grid-cols-3"
                      : "grid-cols-2"
                  } gap-2`}
                >
                  <button
                    type="button"
                    onClick={() => handleCopyUri(qrModalProfile)}
                    className="py-2 px-3 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-cyan-300 flex items-center justify-center gap-1.5 cursor-pointer"
                  >
                    <Copy className="w-4 h-4 shrink-0" />
                    <span className="truncate">
                      Ссылка {getProtocolUriScheme(qrModalProfile.protocol)}
                    </span>
                  </button>
                  {(qrModalProfile.protocol === "amneziawg" ||
                    qrModalProfile.protocol === "awg2" ||
                    qrModalProfile.protocol === "wireguard") && (
                    <button
                      type="button"
                      onClick={() => handleDownloadAwgConf(qrModalProfile)}
                      className="py-2 px-3 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white"
                    >
                      <FileDown className="w-4 h-4 shrink-0" />
                      <span className="truncate">
                        {qrModalProfile.protocol === "wireguard" ? ".conf (WireGuard)" : ".conf (Amnezia)"}
                      </span>
                    </button>
                  )}
                  {isEnigmaKeybookProtocol(qrModalProfile.protocol) && (
                    <button
                      type="button"
                      onClick={() => void handleExportEnigmaKeybook(qrModalProfile)}
                      className={`py-2 px-3 rounded-xl text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white ${
                        isHydraProtocol(qrModalProfile.protocol)
                          ? "bg-sky-600 hover:bg-sky-500"
                          : "bg-amber-600 hover:bg-amber-500"
                      }`}
                    >
                      <FileDown className="w-4 h-4 shrink-0" />
                      <span className="truncate">Файл .nvkey</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => handleExportJson(qrModalProfile)}
                    className="py-2 px-3 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white flex items-center justify-center gap-1.5 cursor-pointer keep-white"
                  >
                    <FileDown className="w-4 h-4 shrink-0" />
                    <span className="truncate">Скачать .json</span>
                  </button>
                </div>

                <div className="p-3 rounded-xl bg-amber-950/30 border border-amber-500/40 text-[11px] text-amber-100 space-y-1.5">
                  <div className="font-bold text-amber-300">
                    Совет по подключению со смартфона:
                  </div>
                  <div>
                    1. <b>Лучше всего использовать NeuroVeil VPN для Android</b> — просто отсканируйте QR-код встроенным сканером (поддерживаются все протоколы, включая Veil, Obscure и Hydra v2).
                  </div>
                  <div>
                    2. Для Hiddify откройте <b>Параметры конфигурации</b> → <b>Регион</b> → <b>«Другой (other)»</b> и включите <b>«Allow Insecure»</b> (для Hysteria 2).
                  </div>
                  <div>
                    3. <b>Также подходят <code>sing-box</code>, v2rayNG / NekoBox</b> или экспорт файла <code>.json</code> / <code>.conf</code>.
                  </div>
                </div>
              </div>
            )}
            <div className="px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] flex justify-end shrink-0">
              <button
                type="button"
                onClick={() => void closePopupWindow()}
                className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
              >
                Закрыть окно
              </button>
            </div>
          </div>
        )}

        {/* POPUP 6: РЕДАКТИРОВАНИЕ КОНФИГУРАЦИИ */}
        {popupMode === "edit" && (
          <div className="flex-1 flex flex-col overflow-hidden">
            {!editingProfile ? (
              <div className="flex-1 flex items-center justify-center p-6 text-xs text-slate-400">
                Загрузка параметров конфигурации...
              </div>
            ) : (
              <>
                <div className="px-4 py-3 border-b border-slate-800 bg-[#0b101d] flex items-center justify-between gap-2 shrink-0">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="p-2 rounded-xl bg-cyan-500/10 text-cyan-400 border border-cyan-500/30 shrink-0">
                      <Edit3 className="w-4 h-4" />
                    </div>
                    <div className="min-w-0">
                      <h3 className="text-sm font-bold text-white truncate">
                        {editingProfile.name}
                      </h3>
                      <p className="text-[11px] text-slate-400 truncate">
                        Протокол:{" "}
                        {editingProfile.protocol === "veil"
                          ? "VEIL HYBRID (QUIC/H3 + H2)"
                          : editingProfile.protocol === "obscure"
                          ? "OBSCURE STEALTH (TLS/H2 • SPLIT)"
                          : isHydraProtocol(editingProfile.protocol)
                          ? "ENIGMA v2 HYDRA (TLS 1.3)"
                          : editingProfile.protocol === "awg2"
                          ? "AMNEZIAWG 2.0"
                          : editingProfile.protocol === "awg_quic"
                          ? "AWG + QUIC PRE-WARM"
                          : editingProfile.protocol === "awg_vless"
                          ? "ГИБРИД AWG + REALITY"
                          : editingProfile.protocol === "amneziawg"
                          ? "AMNEZIA 3.1"
                          : editingProfile.protocol.toUpperCase()}{" "}
                        • ID: {editingProfile.id}
                      </p>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      if (!editModeRaw) {
                        const isAwgOrWg =
                          editingProfile.protocol === "amneziawg" ||
                          editingProfile.protocol === "awg_quic" ||
                          editingProfile.protocol === "awg_vless" ||
                          editingProfile.protocol === "awg2" ||
                          editingProfile.protocol === "wireguard";
                        if (isAwgOrWg) {
                          try {
                            const conf = await invoke<string>("export_awg_conf", {
                              profileId: editingProfile.id,
                              profile: { ...editingProfile, ...editForm },
                            });
                            setEditRawConf(conf);
                          } catch {}
                        }
                        setEditRawJson(JSON.stringify({ ...editingProfile, ...editForm }, null, 2));
                      }
                      setEditModeRaw(!editModeRaw);
                    }}
                    className="px-3 py-1.5 rounded-xl bg-cyan-600/20 hover:bg-cyan-600/30 text-xs font-semibold text-cyan-300 border border-cyan-500/40 flex items-center gap-1.5 transition shrink-0 cursor-pointer"
                  >
                    <FileText className="w-3.5 h-3.5" />
                    {editModeRaw ? "Визуальный редактор" : "Редактировать текст конфига"}
                  </button>
                </div>

                <div className="flex-1 overflow-y-auto p-4 space-y-3.5 custom-scrollbar select-text">
                  {editModeRaw ? (
                    <div className="space-y-3">
                      <div className="flex items-center justify-between flex-wrap gap-2">
                        <div className="flex items-center gap-2">
                          <span className="text-xs text-slate-300 font-bold">Текстовый редактор конфигурации:</span>
                          {(editingProfile.protocol === "amneziawg" ||
                            editingProfile.protocol === "awg_quic" ||
                            editingProfile.protocol === "awg_vless" ||
                            editingProfile.protocol === "awg2" ||
                            editingProfile.protocol === "wireguard") && (
                            <div className="flex items-center gap-1 p-0.5 rounded-lg bg-slate-800 border border-slate-700">
                              <button
                                type="button"
                                onClick={() => setRawTextFormat("conf")}
                                className={`px-2 py-0.5 rounded text-[11px] font-semibold transition cursor-pointer ${
                                  rawTextFormat === "conf" ? "bg-cyan-600 text-white" : "text-slate-400 hover:text-white"
                                }`}
                              >
                                .conf (WireGuard / Amnezia)
                              </button>
                              <button
                                type="button"
                                onClick={() => setRawTextFormat("json")}
                                className={`px-2 py-0.5 rounded text-[11px] font-semibold transition cursor-pointer ${
                                  rawTextFormat === "json" ? "bg-cyan-600 text-white" : "text-slate-400 hover:text-white"
                                }`}
                              >
                                JSON (Sing-box)
                              </button>
                            </div>
                          )}
                        </div>
                        <span className="text-[11px] text-slate-400">
                          {rawTextFormat === "conf" ? "Синтаксис .conf [Interface] / [Peer]" : "Синтаксис JSON"}
                        </span>
                      </div>

                      {rawTextFormat === "conf" ? (
                        <textarea
                          rows={16}
                          value={editRawConf}
                          onChange={(e) => setEditRawConf(e.target.value)}
                          placeholder="[Interface]&#10;PrivateKey = ...&#10;Address = ...&#10;ListenPort = ...&#10;&#10;[Peer]&#10;PublicKey = ...&#10;Endpoint = ..."
                          className="w-full p-3 rounded-xl bg-[#070a12] border border-slate-800 text-xs font-mono text-emerald-300 focus:outline-none focus:border-cyan-500 leading-relaxed"
                        />
                      ) : (
                        <textarea
                          rows={16}
                          value={editRawJson}
                          onChange={(e) => setEditRawJson(e.target.value)}
                          className="w-full p-3 rounded-xl bg-[#070a12] border border-slate-800 text-xs font-mono text-cyan-200 focus:outline-none focus:border-cyan-500 leading-relaxed"
                        />
                      )}
                      <p className="text-[11px] text-slate-400">
                        💡 Вы можете напрямую отредактировать или вставить текст конфигурации. При сохранении параметры будут проверены и применены.
                      </p>
                    </div>
                  ) : (
                    <div className="space-y-3.5">
                      <div className="grid grid-cols-2 gap-3">
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Название профиля</label>
                          <input
                            type="text"
                            value={editForm.name || ""}
                            onChange={(e) => setEditForm({ ...editForm, name: e.target.value })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Сервер / IP</label>
                          <input
                            type="text"
                            value={editForm.server || ""}
                            onChange={(e) => setEditForm({ ...editForm, server: e.target.value })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Порт (сервера)</label>
                          <input
                            type="number"
                            value={editForm.port || 0}
                            onChange={(e) => setEditForm({ ...editForm, port: parseInt(e.target.value, 10) || 0 })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Порт прослушивания (Listen Port)</label>
                          <div className="flex items-center gap-1.5">
                            <input
                              type="number"
                              value={editForm.listen_port ?? ""}
                              placeholder="Случайный / не задан"
                              onChange={(e) =>
                                setEditForm({
                                  ...editForm,
                                  listen_port: e.target.value ? parseInt(e.target.value, 10) || null : null,
                                })
                              }
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                            />
                            <button
                              type="button"
                              onClick={() =>
                                setEditForm({
                                  ...editForm,
                                  listen_port: getRandomInt(10000, 47999),
                                })
                              }
                              className="px-2.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs text-cyan-300 shrink-0 transition cursor-pointer"
                              title="Выбрать случайный порт прослушивания"
                            >
                              🎲
                            </button>
                          </div>
                        </div>
                        {(editingProfile.protocol === "amneziawg" ||
                          editingProfile.protocol === "awg_quic" ||
                          editingProfile.protocol === "awg_vless" ||
                          editingProfile.protocol === "awg2" ||
                          editingProfile.protocol === "wireguard") && (
                          <div className="col-span-2">
                            <label className="flex items-center gap-2.5 p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 hover:border-cyan-500/40 cursor-pointer transition">
                              <input
                                type="checkbox"
                                checked={editForm.auto_rotate_listen_port ?? true}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    auto_rotate_listen_port: e.target.checked,
                                  })
                                }
                                className="w-4 h-4 rounded border-slate-700 bg-slate-900 text-cyan-500 focus:ring-cyan-500"
                              />
                              <div>
                                <div className="text-xs font-semibold text-slate-200">
                                  Менять порт прослушивания (ListenPort) при переподключении
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  При нажатии кнопки «Переподключиться» выбирается новый свободный UDP-порт; основная кнопка подключения сохраняет текущий порт
                                </div>
                              </div>
                            </label>
                          </div>
                        )}
                        {!isEnigmaKeybookProtocol(editingProfile.protocol) && (
                          <div
                            className={
                              editingProfile.protocol !== "amneziawg" &&
                              editingProfile.protocol !== "awg_quic" &&
                              editingProfile.protocol !== "awg_vless" &&
                              editingProfile.protocol !== "awg2" &&
                              editingProfile.protocol !== "wireguard"
                                ? "col-span-1"
                                : "col-span-2"
                            }
                          >
                            <label className="block text-xs text-slate-400 mb-1">SNI / Хост маскировки</label>
                            <input
                              type="text"
                              value={editForm.sni || ""}
                              onChange={(e) => setEditForm({ ...editForm, sni: e.target.value })}
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                            />
                          </div>
                        )}
                        {editingProfile.protocol !== "amneziawg" &&
                          editingProfile.protocol !== "awg_quic" &&
                          editingProfile.protocol !== "awg_vless" &&
                          editingProfile.protocol !== "awg2" &&
                          editingProfile.protocol !== "wireguard" &&
                          editingProfile.protocol !== "veil" &&
                          editingProfile.protocol !== "obscure" &&
                          !isEnigmaKeybookProtocol(editingProfile.protocol) && (
                            <div className={editingProfile.protocol === "tuic" ? "col-span-1" : "col-span-2"}>
                              <label className="block text-xs text-slate-400 mb-1">
                                {editingProfile.protocol === "vless"
                                  ? "UUID пользователя"
                                  : "Пароль / Секретный ключ"}
                              </label>
                              <input
                                type="text"
                                value={editForm.password || editForm.uuid || ""}
                                onChange={(e) => {
                                  const val = e.target.value;
                                  if (editingProfile.protocol === "vless") {
                                    setEditForm({ ...editForm, password: val, uuid: val });
                                  } else {
                                    setEditForm({ ...editForm, password: val });
                                  }
                                }}
                                className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          )}
                        {editingProfile.protocol === "tuic" && (
                          <div className="col-span-2">
                            <label className="block text-xs text-slate-400 mb-1">TUIC UUID</label>
                            <input
                              type="text"
                              value={editForm.uuid || ""}
                              onChange={(e) => setEditForm({ ...editForm, uuid: e.target.value })}
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                            />
                          </div>
                        )}
                      </div>

                      {editingProfile.protocol === "awg_vless" && (
                        <div className="p-3.5 rounded-xl bg-fuchsia-950/20 border border-fuchsia-500/35 space-y-2.5">
                          <div className="text-xs font-bold text-fuchsia-300">
                            Параметры капсулы VLESS Reality Detour (TCP 443):
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Порт VLESS Reality (TCP)</label>
                              <input
                                type="number"
                                value={editForm.vless_port ?? 443}
                                onChange={(e) => setEditForm({ ...editForm, vless_port: parseInt(e.target.value, 10) || 443 })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">UUID VLESS</label>
                              <input
                                type="text"
                                value={editForm.uuid || ""}
                                placeholder="UUID пользователя VLESS"
                                onChange={(e) => setEditForm({ ...editForm, uuid: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Reality Public Key</label>
                              <input
                                type="text"
                                value={editForm.reality_public_key || ""}
                                placeholder="Public Key Reality"
                                onChange={(e) => setEditForm({ ...editForm, reality_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Reality Short ID (sid)</label>
                              <input
                                type="text"
                                value={editForm.reality_short_id || ""}
                                placeholder="0123456789abcdef"
                                onChange={(e) => setEditForm({ ...editForm, reality_short_id: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {(editingProfile.protocol === "amneziawg" ||
                        editingProfile.protocol === "awg_quic" ||
                        editingProfile.protocol === "awg_vless") && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div className="flex items-center justify-between gap-2">
                            <div>
                              <div className="text-xs font-bold text-emerald-400">
                                Параметры Amnezia 3.1 (Header Protection + 32-bit H1-H4):
                              </div>
                              <span className="text-[10px] text-slate-400">
                                Стек обфускации, 32-битные заголовки H1-H4, динамические сдвиги S1-S4 ≥ 12 и Port Hunting
                              </span>
                            </div>
                            <button
                              type="button"
                              onClick={() => {
                                const r = generateRandomAwg31Params();
                                setEditForm({ ...editForm, ...r });
                                showNotice("success", "Параметры Amnezia 3.1 (включая 32-битные H1-H4) рандомизированы!");
                              }}
                              className="px-2.5 py-1 rounded-lg bg-emerald-600/30 hover:bg-emerald-600/50 border border-emerald-500/40 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 transition shrink-0 cursor-pointer"
                            >
                              🎲 Рандомизировать 3.1
                            </button>
                          </div>

                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.0.2/32"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">HeaderProtectionKey (Base64 32 байта)</label>
                              <input
                                type="text"
                                value={editForm.awg_header_protection_key || ""}
                                placeholder="Base64 32 байта"
                                onChange={(e) => setEditForm({ ...editForm, awg_header_protection_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">Диапазон перебора портов (Port Hunting Range)</label>
                              <input
                                type="text"
                                value={editForm.awg_hop_ports || ""}
                                placeholder="20000:65000"
                                onChange={(e) => setEditForm({ ...editForm, awg_hop_ports: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2 grid grid-cols-3 gap-2">
                              <div>
                                <label className="block text-[10px] text-slate-400">Jc (Мусорные пакеты)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jc ?? 5}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jc: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                              <div>
                                <label className="block text-[10px] text-slate-400">Jmin (Мин. размер)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jmin ?? 10}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jmin: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                              <div>
                                <label className="block text-[10px] text-slate-400">Jmax (Макс. размер)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jmax ?? 50}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jmax: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                            </div>

                            <div className="col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-1">Сдвиги пакетов S1 - S4 (Amnezia 3.1: каждый ≥ 12 байт)</label>
                              <div className="grid grid-cols-4 gap-2">
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S1"
                                    value={editForm.awg_s1 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s1: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S1</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S2"
                                    value={editForm.awg_s2 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s2: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S2</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S3"
                                    value={editForm.awg_s3 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s3: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S3</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S4"
                                    value={editForm.awg_s4 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s4: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S4</span>
                                </div>
                              </div>
                            </div>

                            <div className="col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-1">Заголовки H1 - H4 (1, 2, 3, 4)</label>
                              <div className="grid grid-cols-4 gap-2">
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H1"
                                    value={editForm.awg_h1 ?? "1"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h1: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H1</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H2"
                                    value={editForm.awg_h2 ?? "2"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h2: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H2</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H3"
                                    value={editForm.awg_h3 ?? "3"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h3: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H3</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H4"
                                    value={editForm.awg_h4 ?? "4"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h4: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H4</span>
                                </div>
                              </div>
                            </div>

                            <div className="col-span-2 pt-1 border-t border-slate-800">
                              <label className="block text-[10px] text-slate-400 mb-1">Таймеры и параметры рукопожатия Amnezia 3.1</label>
                              <div className="grid grid-cols-3 gap-2">
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RekeyAfterTime</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_rekey_after_time ?? ""}
                                    placeholder="100-120"
                                    onChange={(e) => setEditForm({ ...editForm, awg_rekey_after_time: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RekeyTimeout</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_rekey_timeout ?? ""}
                                    placeholder="3-7"
                                    onChange={(e) => setEditForm({ ...editForm, awg_rekey_timeout: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RejectAfterTime</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_reject_after_time ?? ""}
                                    placeholder="150-180"
                                    onChange={(e) => setEditForm({ ...editForm, awg_reject_after_time: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">KeepaliveTimeout</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_keepalive_timeout ?? ""}
                                    placeholder="5-15"
                                    onChange={(e) => setEditForm({ ...editForm, awg_keepalive_timeout: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">MaxHandshakeAttempts</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_max_handshake_attempts ?? ""}
                                    placeholder="15-20"
                                    onChange={(e) => setEditForm({ ...editForm, awg_max_handshake_attempts: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">PersistentKeepalive</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_persistent_keepalive ?? ""}
                                    placeholder="25-35"
                                    onChange={(e) => setEditForm({ ...editForm, awg_persistent_keepalive: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                              </div>
                            </div>
                          </div>
                        </div>
                      )}

                      {(editingProfile.protocol === "veil" || editingProfile.protocol === "obscure") && (
                        <div
                          className={`p-3.5 rounded-xl border space-y-3 ${
                            editingProfile.protocol === "obscure"
                              ? "bg-purple-950/20 border-purple-500/35"
                              : "bg-emerald-950/20 border-emerald-500/35"
                          }`}
                        >
                          <div>
                            <div
                              className={`text-xs font-bold ${
                                editingProfile.protocol === "obscure" ? "text-purple-300" : "text-emerald-300"
                              }`}
                            >
                              {editingProfile.protocol === "obscure"
                                ? "Параметры NeuroVeil Obscure Stealth (TLS 1.3 HTTP/2 • Split-HTTP)"
                                : "Параметры NeuroVeil Veil Hybrid (QUIC/H3 BBR + авто-фоллбэк H2)"}
                            </div>
                            <span className="text-[10px] text-slate-400">
                              {editingProfile.protocol === "obscure"
                                ? "Защищённый TCP TLS 1.3 транспорт: H2 Multiplex или Split-HTTP (<10 КБ POST + GET), умный паддинг и опциональный CDN/Relay."
                                : "Высокоскоростной QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) с мгновенным авто-фоллбэком в TLS 1.3 HTTP/2, Anti-TLS-in-TLS умным паддингом и HTTPS-фасадом."}
                            </span>
                          </div>

                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                            <div className="sm:col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-0.5">
                                Мастер-секрет (HMAC-SHA256, 32 байта Base64URL/Hex)
                              </label>
                              <input
                                type="text"
                                value={editForm.veil_secret || editForm.password || ""}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    veil_secret: e.target.value,
                                    password: e.target.value,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                              />
                            </div>
                            <div className="sm:col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-0.5">
                                SHA-256 отпечаток сертификата VPS (Pinning, опц.)
                              </label>
                              <input
                                type="text"
                                placeholder="64 hex-символа SHA-256 (защита от MITM)"
                                value={editForm.veil_cert_sha256 || ""}
                                onChange={(e) =>
                                  setEditForm({ ...editForm, veil_cert_sha256: e.target.value.trim() })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                              />
                            </div>

                            {editingProfile.protocol === "obscure" && (
                              <>
                                <div>
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    Режим Obscure
                                  </label>
                                  <select
                                    value={editForm.obscure_mode === "split" ? "split" : "h2"}
                                    onChange={(e) =>
                                      setEditForm({
                                        ...editForm,
                                        obscure_mode: e.target.value === "split" ? "split" : "h2",
                                      })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-purple-500 focus:outline-none"
                                  >
                                    <option value="h2">TLS 1.3 HTTP/2 Multiplex</option>
                                    <option value="split">Split-HTTP (&lt;10 КБ / CDN)</option>
                                  </select>
                                </div>
                                <div>
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    Размер чанка Split-HTTP (КБ)
                                  </label>
                                  <input
                                    type="number"
                                    min={2}
                                    max={15}
                                    value={editForm.obscure_chunk_kb ?? 10}
                                    onChange={(e) =>
                                      setEditForm({
                                        ...editForm,
                                        obscure_chunk_kb: Math.max(2, Math.min(15, Number(e.target.value) || 10)),
                                      })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                                  />
                                </div>
                                <div className="sm:col-span-2">
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    CDN / Relay URL (опционально)
                                  </label>
                                  <input
                                    type="text"
                                    placeholder="https://cdn.example.com (опц.)"
                                    value={editForm.obscure_relay_url || ""}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, obscure_relay_url: e.target.value.trim() })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                                  />
                                </div>
                              </>
                            )}
                          </div>

                          <div className="flex flex-wrap gap-4 pt-1">
                            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                              <input
                                type="checkbox"
                                checked={editForm.veil_padding ?? true}
                                onChange={(e) => setEditForm({ ...editForm, veil_padding: e.target.checked })}
                              />
                              <span>Anti-TLS-in-TLS Smart Padding</span>
                            </label>
                            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                              <input
                                type="checkbox"
                                checked={editForm.tls_fragment ?? true}
                                onChange={(e) => setEditForm({ ...editForm, tls_fragment: e.target.checked })}
                              />
                              <span>Фрагментация TCP ClientHello (опц.)</span>
                            </label>
                            {editingProfile.protocol === "veil" && (
                              <>
                                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                                  <input
                                    type="checkbox"
                                    checked={Boolean(editForm.veil_quic_obfs)}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, veil_quic_obfs: e.target.checked })
                                    }
                                  />
                                  <span>Обфускация QUIC Initial (Salamander)</span>
                                </label>
                                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                                  <input
                                    type="checkbox"
                                    checked={editForm.veil_auto_fallback ?? true}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, veil_auto_fallback: e.target.checked })
                                    }
                                  />
                                  <span>Happy Eyeballs + фоллбэк TLS/H2 и возврат на QUIC</span>
                                </label>
                              </>
                            )}
                          </div>
                        </div>
                      )}

                      {isHydraProtocol(editingProfile.protocol) && (
                        <div className="p-3.5 rounded-xl bg-sky-950/20 border border-sky-500/35 space-y-3">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div>
                              <div className="text-xs font-bold text-sky-300">
                                Параметры NeuroVeil Enigma v2 Hydra (TLS 1.3 • Микро-потоки)
                              </div>
                              <span className="text-[10px] text-slate-400">
                                Короткие TLS 1.3 + HTTP/1.1 микро-потоки (&lt;13 КБ/сокет), 16КБ книга .nvkey, пул прогретых соединений и опциональный CDN/Relay.
                              </span>
                            </div>
                            <span
                              className={`text-[10px] px-2 py-0.5 rounded-full border font-mono font-bold shrink-0 ${
                                (editForm.enigma_keybook || editForm.enigma_key_path || "").trim()
                                  ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                                  : "bg-rose-500/15 text-rose-300 border-rose-500/40"
                              }`}
                            >
                              {(editForm.enigma_keybook || editForm.enigma_key_path || "").trim()
                                ? ".nvkey ✓ (16 384 Б)"
                                : "Нет .nvkey файла"}
                            </span>
                          </div>

                          <div className="p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 flex flex-wrap items-center justify-between gap-2">
                            <div className="min-w-0 flex-1">
                              <div className="text-[11px] font-semibold text-slate-200">
                                Файл ключ-книги (.nvkey)
                              </div>
                              <div className="text-[10px] text-slate-400 font-mono truncate">
                                {editForm.enigma_key_path
                                  ? editForm.enigma_key_path
                                  : editForm.enigma_keybook
                                  ? "Встроена в профиль (Base64 • 16 384 Б)"
                                  : "Файл .nvkey не привязан — импортируйте файл с VPS"}
                              </div>
                            </div>
                            <div className="flex items-center gap-1.5 shrink-0">
                              <button
                                type="button"
                                onClick={() =>
                                  void handleExportEnigmaKeybook({
                                    ...editingProfile,
                                    ...editForm,
                                  } as VpnProfile)
                                }
                                className="px-2.5 py-1.5 rounded-lg bg-sky-600/25 hover:bg-sky-600/40 border border-sky-500/40 text-[11px] font-semibold text-sky-200 flex items-center gap-1 cursor-pointer transition"
                              >
                                <FileDown className="w-3.5 h-3.5" />
                                <span>Экспорт .nvkey</span>
                              </button>
                              <button
                                type="button"
                                onClick={() => void handleImportEnigmaKeybook(editingProfile.id)}
                                className="px-2.5 py-1.5 rounded-lg bg-cyan-600/25 hover:bg-cyan-600/40 border border-cyan-500/40 text-[11px] font-semibold text-cyan-200 flex items-center gap-1 cursor-pointer transition"
                              >
                                <FolderOpen className="w-3.5 h-3.5" />
                                <span>Импорт .nvkey</span>
                              </button>
                            </div>
                          </div>

                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                TLS 1.3 SNI (маскировка)
                              </label>
                              <input
                                type="text"
                                value={editForm.sni ?? ""}
                                placeholder="www.microsoft.com"
                                onChange={(e) => setEditForm({ ...editForm, sni: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                CDN / Relay URL (обход бана IP VPS)
                              </label>
                              <input
                                type="text"
                                value={editForm.hydra_relay_url || ""}
                                placeholder="https://worker.example.com (опц.)"
                                onChange={(e) => setEditForm({ ...editForm, hydra_relay_url: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Лимит на сокет (КБ, 4–12)
                              </label>
                              <input
                                type="number"
                                min={4}
                                max={12}
                                value={editForm.hydra_max_chunk_kb ?? 11}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    hydra_max_chunk_kb: Number(e.target.value) || 11,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Пул TLS-сокетов (2–16)
                              </label>
                              <input
                                type="number"
                                min={2}
                                max={16}
                                value={editForm.hydra_pool_size ?? 6}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    hydra_pool_size: Number(e.target.value) || 6,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                WireGuard Private Key {!editForm.awg_private_key && !editForm.password && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Base64 PrivateKey"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                WireGuard Server Public Key {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Base64 PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address IPv4</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.8.2/24"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address IPv6 (опц.)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address_v6 || ""}
                                placeholder="fd00:10:8:8::2/64"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address_v6: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "awg2" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div>
                            <div className="text-xs font-bold text-teal-400">Параметры AmneziaWG 2.0:</div>
                            <span className="text-[10px] text-slate-400">
                              Чистая конфигурация (PrivateKey, Address, DNS 1.1.1.1, MTU 1420, PublicKey, PresharedKey, Endpoint)
                            </span>
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.1.2/24"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "wireguard" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div>
                            <div className="text-xs font-bold text-rose-400">Параметры стандартного WireGuard:</div>
                            <span className="text-[10px] text-slate-400">Чистый протокол WireGuard (без обфускации AWG)</span>
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.0.2/32"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">PersistentKeepalive (секунды)</label>
                              <input
                                type="text"
                                value={editForm.awg_persistent_keepalive || "25"}
                                placeholder="25"
                                onChange={(e) => setEditForm({ ...editForm, awg_persistent_keepalive: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "hysteria2" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-2">
                          <div className="text-xs font-bold text-cyan-400">Параметры Hysteria 2:</div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Пароль обфускации Salamander</label>
                              <input
                                type="text"
                                value={editForm.obfs_password || ""}
                                onChange={(e) => setEditForm({ ...editForm, obfs_password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Port Hopping Range</label>
                              <input
                                type="text"
                                value={editForm.hop_ports || ""}
                                placeholder="20000:65000"
                                onChange={(e) => setEditForm({ ...editForm, hop_ports: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                    </div>
                  )}
                </div>

                <div className="flex justify-end gap-2.5 px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] shrink-0">
                  <button
                    type="button"
                    onClick={() => void closePopupWindow()}
                    className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-medium text-slate-300 transition cursor-pointer"
                  >
                    Отмена
                  </button>
                  <button
                    type="button"
                    onClick={handleSaveEditedProfile}
                    disabled={editSaving}
                    className="px-5 py-1.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-xs font-bold text-white shadow-lg shadow-cyan-600/30 transition flex items-center gap-2 cursor-pointer keep-white"
                  >
                    {editSaving ? "Сохранение..." : "Сохранить изменения"}
                  </button>
                </div>
              </>
            )}
          </div>
        )}

        {/* POPUP 7: РАСШИРЕННАЯ НАСТРОЙКА ПРАВИЛ РАЗДЕЛЬНОГО ТУННЕЛИРОВАНИЯ (ДВОЙНОЕ ОКНО ДЛЯ ОБОИХ РЕЖИМОВ) */}
        {popupMode === "routing_rules" && (() => {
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
        })()}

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
        {popupMode === "vps_admin" &&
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
                            placeholder={"-----BEGIN OPENSSH PRIVATE KEY-----\n...\n-----END OPENSSH PRIVATE KEY-----"}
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
                      </div>
                    </div>
                  );
                })()}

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
          ))}

        {/* POPUP 12: ОФОРМЛЕНИЕ ПОДПИСКИ PREMIUM */}
        {popupMode === "premium_buy" && (
          <PremiumBuyPopup
            premium={premiumState}
            isLightTheme={isLightTheme}
            onPremiumUpdated={(next) => {
              setPremiumState(next);
            }}
            onClose={() => void closePopupWindow()}
          />
        )}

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
        opacity: isMobilePlatform ? 1 : windowOpacity / 100,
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
                      ? `Премиум (${activePremiumSubForMenu?.plan_name || premiumState.plan_name || "Активен"} • ${livePremiumDaysLeft} дн.)`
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
                          {livePremiumDaysLeft}
                          {language === "en" ? "d" : "д"}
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
              onOpenLogs={() => void openPopupWindow("logs")}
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
                                ? `0 2px 10px -2px ${protoMeta.accent}35`
                                : `0 0 14px ${protoMeta.accent}38`,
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
              try {
                setConnecting(true);
                const st = await invoke<VpnStatus>("disconnect_vpn");
                applyStatusUpdate(st);
                showNotice("info", "VPN отключён");
              } catch (err: any) {
                showNotice("error", String(err));
              } finally {
                setConnecting(false);
              }
            }}
            onOpenBuyModal={() => void openPopupWindow("premium_buy")}
            showNotice={showNotice}
          />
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
                    const isSelected = selectedProfileId === prof.id;
                    return (
                    <div
                      key={prof.id}
                      style={
                        !isPrem && isSelected
                          ? {
                              borderColor: protoMeta.accent,
                              boxShadow: `0 0 14px -4px ${protoMeta.accent}55`,
                            }
                          : undefined
                      }
                      className={`relative overflow-hidden p-3 rounded-xl flex flex-col gap-2 ${
                        isPrem
                          ? isSelected
                            ? "nv-tile-selected"
                            : "nv-tile-premium"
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
                            if (!isPrem) {
                              await handlePinProfileOnPc(prof.id);
                            }
                            handleQuickSwitchProfile(prof.id);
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

                {/* Автоматическая база сайтов и IP РФ мимо VPN (geoip-ru + geosite-ru) */}
                <div className="p-2.5 px-3 rounded-xl nv-key-row flex items-center justify-between gap-2.5">
                  <div
                    onClick={() => void handleToggleBypassRu()}
                    className="min-w-0 flex-1 cursor-pointer pr-1"
                  >
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span className="text-[11.5px] font-bold text-white">
                        Сайты и IP РФ мимо VPN
                      </span>
                      <span
                        className={`text-[9px] font-mono font-bold px-1.5 py-0.5 rounded-md ${
                          (routing.bypass_ru ?? true)
                            ? "bg-emerald-500/18 text-emerald-300"
                            : "nv-vps-chip text-slate-400"
                        }`}
                      >
                        geoip-ru + geosite-ru
                      </span>
                    </div>
                    <div className="text-[10px] text-slate-400 mt-0.5 leading-snug">
                      Российские сайты (включая .com/.net вроде ixbt.com, habr.com, vk.com) и IP РФ открываются напрямую
                    </div>
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      type="button"
                      disabled={updatingRuRulesets}
                      onClick={() => void handleUpdateRuRulesets()}
                      title="Скачать свежую базу geoip-ru.srs и geosite-ru.srs"
                      className="px-2 py-1 rounded-lg nv-tonal-btn text-[10px] font-semibold text-slate-300 hover:text-white disabled:opacity-50 flex items-center gap-1 cursor-pointer transition"
                    >
                      <RefreshCw
                        className={`w-3 h-3 ${updatingRuRulesets ? "animate-spin" : ""}`}
                      />
                      <span className="hidden sm:inline">
                        {updatingRuRulesets ? "Обнов..." : "База"}
                      </span>
                    </button>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={routing.bypass_ru ?? true}
                      onClick={() => void handleToggleBypassRu()}
                      className={`w-9 h-5 rounded-full transition-all p-0.5 shrink-0 flex items-center cursor-pointer ${
                        (routing.bypass_ru ?? true)
                          ? "theme-toggle-on"
                          : "nv-toggle-track"
                      }`}
                    >
                      <div
                        className={`w-4 h-4 rounded-full bg-white shadow-sm transform transition-transform ${
                          (routing.bypass_ru ?? true) ? "translate-x-4" : "translate-x-0"
                        }`}
                      />
                    </button>
                  </div>
                </div>

                {/* Предустановки маршрутизации */}
                <div className="pt-2 space-y-3 border-t border-white/6">
                  <div className="flex items-start justify-between gap-2">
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
                                void openPopupWindow(
                                  "routing_rules",
                                  routingProfileId || selectedProfileId || null,
                                  `${prTarget}|${pr.id}`
                                );
                              }}
                              className="text-slate-400 hover:text-cyan-300 p-0.5 opacity-60 group-hover:opacity-100 transition cursor-pointer"
                              title="Редактировать предустановку"
                            >
                              <Edit3 className="w-3 h-3" />
                            </button>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                handleDeletePreset(pr.id);
                              }}
                              className="text-slate-400 hover:text-rose-400 p-0.5 opacity-60 group-hover:opacity-100 transition cursor-pointer"
                              title="Удалить пресет"
                            >
                              <X className="w-3 h-3" />
                            </button>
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
              <div data-tour="network-mode" className="p-4 rounded-2xl nv-vps-card space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5">
                    <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                      <Globe className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                    </div>
                    <div>
                      <h3 className="text-xs font-bold text-white">Режим работы сети</h3>
                      <p className="text-[10.5px] text-slate-400">
                        Системный VpnService (Layer-3 TUN через libbox)
                      </p>
                    </div>
                  </div>
                  <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 font-semibold font-mono">
                    Android TUN
                  </span>
                </div>
                <p className="text-[11px] text-slate-400 leading-relaxed">
                  На Android весь трафик выбранных приложений и доменов перехватывается через системный интерфейс VpnService без root-прав.
                </p>
              </div>
            ) : (
              <div data-tour="network-mode" className="p-4 rounded-2xl nv-vps-card space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2.5">
                    <div className="w-8 h-8 rounded-xl bg-cyan-500/12 flex items-center justify-center shrink-0">
                      <Globe className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                    </div>
                    <div>
                      <h3 className="text-xs font-bold text-white">Режим работы сети</h3>
                      <p className="text-[10.5px] text-slate-400">
                        Выбор способа перехвата сетевого трафика в Windows
                      </p>
                    </div>
                  </div>
                  <span className="text-[10px] px-2.5 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 font-semibold font-mono">
                    {routing.mode === "tun"
                      ? "TUN-режим"
                      : routing.mode === "winpkfilter"
                        ? "WinpkFilter"
                        : "System Proxy"}
                  </span>
                </div>

                <div className="nv-stats-strip p-1.5 rounded-xl grid grid-cols-1 sm:grid-cols-3 gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("system_proxy")}
                    className={`routing-segment-btn p-3 rounded-lg text-left transition-all cursor-pointer ${
                      routing.mode === "system_proxy" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between mb-1">
                      <span className="text-xs font-bold">System Proxy</span>
                      <Globe className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[11px] opacity-75 leading-relaxed">
                      Легкий режим без прав администратора (браузеры, Telegram, Discord).
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("winpkfilter")}
                    className={`routing-segment-btn p-3 rounded-lg text-left transition-all cursor-pointer ${
                      routing.mode === "winpkfilter" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between mb-1">
                      <span className="text-xs font-bold">WinpkFilter</span>
                      <Cpu className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[11px] opacity-75 leading-relaxed">
                      По процессам (без Wintun): остальные приложения идут 100% напрямую.
                    </p>
                  </button>

                  <button
                    type="button"
                    onClick={() => handleQuickSwitchMode("tun")}
                    className={`routing-segment-btn p-3 rounded-lg text-left transition-all cursor-pointer ${
                      routing.mode === "tun" ? "is-active" : ""
                    }`}
                  >
                    <div className="flex items-center justify-between mb-1">
                      <span className="text-xs font-bold">TUN-режим (Вирт. адаптер)</span>
                      <Zap className={`w-4 h-4 ${currentTheme.styles.accentText}`} />
                    </div>
                    <p className="text-[11px] opacity-75 leading-relaxed">
                      Перехватывает весь трафик ПК, включая игры и любые приложения.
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

              {/* Window Opacity Slider — только для Desktop */}
              {!isMobilePlatform && (
                <div className="pt-3 border-t border-white/6 space-y-2">
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <Sliders className={`w-3.5 h-3.5 ${currentTheme.styles.accentText}`} />
                      <h4 className="text-[11.5px] font-bold text-white">Прозрачность окна приложения</h4>
                    </div>
                    <span className="text-[10.5px] px-2.5 py-0.5 rounded-full bg-cyan-500/16 text-cyan-300 font-mono font-bold">
                      {windowOpacity}%
                    </span>
                  </div>

                  <div className="flex items-center gap-2">
                    <span className="text-[10px] text-slate-400 font-mono">70%</span>
                    <input
                      type="range"
                      min={70}
                      max={100}
                      step={1}
                      value={windowOpacity}
                      onChange={(e) => handleUpdateOpacity(parseInt(e.target.value, 10))}
                      className="flex-1 cursor-pointer h-1.5 rounded-lg appearance-none"
                    />
                    <span className="text-[10px] text-slate-400 font-mono">100%</span>
                    <button
                      type="button"
                      onClick={() => handleUpdateOpacity(100)}
                      className="px-2 py-1 rounded-lg nv-tonal-btn text-[10px] font-semibold text-slate-300 cursor-pointer"
                    >
                      100%
                    </button>
                  </div>
                </div>
              )}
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
        )}

        {/* TAB 6: ABOUT & DEVELOPER (MoDiE) */}
        {activeTab === "about" && (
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
                    onClick={() => handleCheckUpdate(false)}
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
                      onClick={() => void handleInstallUpdate()}
                      title={`Обновить до v${updateInfo.latest_version}`}
                      className="h-8 px-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-[11px] font-bold text-white transition flex items-center gap-1 cursor-pointer shadow-sm shadow-emerald-600/25 keep-white whitespace-nowrap"
                    >
                      <Download className={`w-3.5 h-3.5 shrink-0 ${installingUpdate ? "animate-bounce" : ""}`} />
                      <span>
                        {installingUpdate
                          ? "..."
                          : `v${updateInfo.latest_version}`}
                      </span>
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
                      Stable v{APP_VERSION}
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

                <div className="flex items-center gap-2 w-full md:w-auto shrink-0">
                  <button
                    type="button"
                    onClick={() => handleOpenExternalUrl("https://discord.gg/A2yFtWwXnu")}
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
                    onClick={() => {
                      setTourReturnTab("about");
                      setActiveTab("dashboard");
                      setShowOnboardingTour(true);
                    }}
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
                    onClick={() => {
                      setArchitectureDocLang("ru");
                      setShowArchitectureDoc(true);
                    }}
                    className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-cyan-300 hover:text-cyan-200 flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
                  >
                    <FileText className="w-3.5 h-3.5 shrink-0" />
                    <span>{language === "en" ? "Read (RU)" : "Ознакомиться (RU)"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setArchitectureDocLang("en");
                      setShowArchitectureDoc(true);
                    }}
                    className="h-8 px-3 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 hover:text-white flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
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
                    onClick={() => {
                      setPrivacyPolicyLang("ru");
                      setShowPrivacyPolicy(true);
                    }}
                    className="h-8 px-3.5 rounded-xl nv-tonal-btn text-xs font-semibold text-emerald-300 hover:text-emerald-200 flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
                  >
                    <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                    <span>{language === "en" ? "Read (RU)" : "Ознакомиться (RU)"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setPrivacyPolicyLang("en");
                      setShowPrivacyPolicy(true);
                    }}
                    className="h-8 px-3 rounded-xl nv-tonal-btn text-xs font-semibold text-slate-300 hover:text-white flex items-center gap-1.5 cursor-pointer transition whitespace-nowrap"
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
                    Актуальная версия v{APP_VERSION}
                  </span>
                )}
              </div>

              <div className="p-3.5 rounded-xl nv-stats-strip flex flex-col md:flex-row md:items-center justify-between gap-3">
                <div className="space-y-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-bold text-white">
                      NeuroVeil VPN v{updateInfo?.current_version || APP_VERSION} (Build {APP_BUILD})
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
                    onClick={() => handleCheckUpdate(false)}
                    className="h-8 px-3.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-xs font-semibold text-white transition flex items-center gap-1.5 cursor-pointer shadow-sm shadow-cyan-600/20 keep-white"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                    {checkingUpdate ? "Проверка обновлений..." : "Проверить обновления"}
                  </button>

                  {updateInfo?.has_update && (
                    <button
                      type="button"
                      disabled={installingUpdate}
                      onClick={() => void handleInstallUpdate()}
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
                    handleUpdateSystemSettings({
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
                          onClick={() => void handleInstallUpdate()}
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
                  <span className="text-[8.5px] leading-none truncate max-w-full">Главная</span>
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
              <span className="text-[8.5px] leading-none truncate max-w-full">Премиум</span>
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
              <span className="text-[8.5px] leading-none truncate max-w-full">Обход</span>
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
              <span className="text-[8.5px] leading-none truncate max-w-full">Опции</span>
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
              <span className="text-[8.5px] leading-none truncate max-w-full">О нас</span>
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

      <PrivacyPolicyModal
        open={showPrivacyPolicy}
        initialLang={privacyPolicyLang}
        isLightTheme={isLightTheme}
        onClose={() => setShowPrivacyPolicy(false)}
        onOpenExternalUrl={handleOpenExternalUrl}
      />
      <AppArchitectureModal
        open={showArchitectureDoc}
        initialLang={architectureDocLang}
        isLightTheme={isLightTheme}
        onClose={() => setShowArchitectureDoc(false)}
        onOpenExternalUrl={handleOpenExternalUrl}
      />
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
    </div>
  );
}
