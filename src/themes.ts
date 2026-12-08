export interface ThemeVars {
  bgApp: string;
  bgSidebar: string;
  bgCard: string;
  bgCardAlt: string;
  bgInput: string;
  borderCard: string;
  colorAccent: string;
  colorAccentBorder: string;
  colorAccentBg: string;
  colorAccentGlow: string;
  btnGradFrom: string;
  btnGradTo: string;
  btnGradFromHover: string;
  btnGradToHover: string;
  navGradFrom: string;
  navGradTo: string;
}

export interface ThemeStyles {
  appBg: string;
  sidebarBg: string;
  topbarBg: string;
  cardBg: string;
  cardBorder: string;
  cardAltBg: string;
  accentText: string;
  accentGlow: string;
  buttonPrimary: string;
  activeNavGradient: string;
  brandGlow: string;
}

export interface Theme {
  id: string;
  name: string;
  description: string;
  badge: string;
  isLight?: boolean;
  preview: {
    bg: string;
    card: string;
    accent: string;
    secondary: string;
  };
  vars: ThemeVars;
  styles: ThemeStyles;
}

function buildStyles(vars: ThemeVars, isLight?: boolean): ThemeStyles {
  return {
    appBg: vars.bgApp,
    sidebarBg: vars.bgSidebar,
    topbarBg: vars.bgSidebar,
    cardBg: vars.bgCard,
    cardBorder: vars.borderCard,
    cardAltBg: vars.bgCardAlt,
    accentText: "text-cyan-400",
    accentGlow: "shadow-cyan-500/25",
    buttonPrimary: isLight
      ? "bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 !text-white font-semibold shadow-md"
      : "bg-gradient-to-r from-cyan-600 to-indigo-600 hover:from-cyan-500 hover:to-indigo-500 text-white shadow-lg",
    activeNavGradient:
      "bg-gradient-to-r from-cyan-500/20 to-indigo-500/10 text-cyan-300 border border-cyan-500/30 shadow-sm",
    brandGlow: "shadow-cyan-500/20 border-cyan-500/40",
  };
}

function createTheme(
  id: string,
  name: string,
  description: string,
  badge: string,
  preview: { bg: string; card: string; accent: string; secondary: string },
  vars: ThemeVars,
  isLight = false
): Theme {
  return {
    id,
    name,
    description,
    badge,
    isLight,
    preview,
    vars,
    styles: buildStyles(vars, isLight),
  };
}

export const THEMES: Theme[] = [
  createTheme(
    "obsidian_cyan",
    "Obsidian Cyan",
    "Глубокий нейтральный карбон с ледяными голубыми акцентами и свечением",
    "По умолчанию",
    {
      bg: "#06070b",
      card: "#0c0e15",
      accent: "#22d3ee",
      secondary: "#3b82f6",
    },
    {
      bgApp: "#06070b",
      bgSidebar: "#090b10",
      bgCard: "#0c0e15",
      bgCardAlt: "#080a0f",
      bgInput: "#090b11",
      borderCard: "rgba(148, 163, 184, 0.11)",
      colorAccent: "#22d3ee",
      colorAccentBorder: "rgba(34, 211, 238, 0.34)",
      colorAccentBg: "rgba(6, 182, 212, 0.14)",
      colorAccentGlow: "rgba(34, 211, 238, 0.32)",
      btnGradFrom: "#0891b2",
      btnGradTo: "#2563eb",
      btnGradFromHover: "#06b6d4",
      btnGradToHover: "#3b82f6",
      navGradFrom: "rgba(6, 182, 212, 0.18)",
      navGradTo: "rgba(37, 99, 235, 0.08)",
    }
  ),
  createTheme(
    "amoled_black",
    "Pure AMOLED Black",
    "Идеально черный OLED-фон с платиновыми гранями и мягким белым свечением",
    "OLED Minimal",
    {
      bg: "#000000",
      card: "#0a0a0d",
      accent: "#f4f4f5",
      secondary: "#71717a",
    },
    {
      bgApp: "#000000",
      bgSidebar: "#050507",
      bgCard: "#0a0a0d",
      bgCardAlt: "#050507",
      bgInput: "#08080b",
      borderCard: "rgba(255, 255, 255, 0.09)",
      colorAccent: "#f4f4f5",
      colorAccentBorder: "rgba(255, 255, 255, 0.28)",
      colorAccentBg: "rgba(255, 255, 255, 0.10)",
      colorAccentGlow: "rgba(255, 255, 255, 0.24)",
      btnGradFrom: "#52525b",
      btnGradTo: "#27272a",
      btnGradFromHover: "#71717a",
      btnGradToHover: "#3f3f46",
      navGradFrom: "rgba(255, 255, 255, 0.16)",
      navGradTo: "rgba(255, 255, 255, 0.05)",
    }
  ),
  createTheme(
    "carbon_emerald",
    "Carbon Emerald",
    "Матовый тёмный антрацит с чистыми изумрудно-мятными нотами",
    "Мятный Неон",
    {
      bg: "#060809",
      card: "#0b0f10",
      accent: "#34d399",
      secondary: "#14b8a6",
    },
    {
      bgApp: "#060809",
      bgSidebar: "#090c0d",
      bgCard: "#0b0f10",
      bgCardAlt: "#080b0c",
      bgInput: "#090d0e",
      borderCard: "rgba(148, 163, 184, 0.11)",
      colorAccent: "#34d399",
      colorAccentBorder: "rgba(52, 211, 153, 0.34)",
      colorAccentBg: "rgba(16, 185, 129, 0.14)",
      colorAccentGlow: "rgba(52, 211, 153, 0.30)",
      btnGradFrom: "#059669",
      btnGradTo: "#0d9488",
      btnGradFromHover: "#10b981",
      btnGradToHover: "#14b8a6",
      navGradFrom: "rgba(16, 185, 129, 0.18)",
      navGradTo: "rgba(20, 184, 166, 0.08)",
    }
  ),
  createTheme(
    "graphite_violet",
    "Graphite Amethyst",
    "Строгий графит с благородными аметистовыми акцентами и подсветкой",
    "Аметист",
    {
      bg: "#07070b",
      card: "#0d0d14",
      accent: "#c084fc",
      secondary: "#818cf8",
    },
    {
      bgApp: "#07070b",
      bgSidebar: "#0a0a10",
      bgCard: "#0d0d14",
      bgCardAlt: "#09090e",
      bgInput: "#0b0b11",
      borderCard: "rgba(161, 161, 170, 0.11)",
      colorAccent: "#c084fc",
      colorAccentBorder: "rgba(192, 132, 252, 0.34)",
      colorAccentBg: "rgba(168, 85, 247, 0.14)",
      colorAccentGlow: "rgba(192, 132, 252, 0.32)",
      btnGradFrom: "#9333ea",
      btnGradTo: "#4f46e5",
      btnGradFromHover: "#a855f7",
      btnGradToHover: "#6366f1",
      navGradFrom: "rgba(168, 85, 247, 0.18)",
      navGradTo: "rgba(99, 102, 241, 0.08)",
    }
  ),
  createTheme(
    "onyx_crimson",
    "Onyx Crimson",
    "Чёрный матовый оникс с яркими рубиново-коралловыми нотами",
    "Рубин",
    {
      bg: "#070607",
      card: "#0e0c0e",
      accent: "#fb7185",
      secondary: "#f43f5e",
    },
    {
      bgApp: "#070607",
      bgSidebar: "#0b090b",
      bgCard: "#0e0c0e",
      bgCardAlt: "#090809",
      bgInput: "#0c0a0c",
      borderCard: "rgba(161, 161, 170, 0.11)",
      colorAccent: "#fb7185",
      colorAccentBorder: "rgba(251, 113, 133, 0.34)",
      colorAccentBg: "rgba(244, 63, 94, 0.14)",
      colorAccentGlow: "rgba(244, 63, 94, 0.32)",
      btnGradFrom: "#e11d48",
      btnGradTo: "#db2777",
      btnGradFromHover: "#f43f5e",
      btnGradToHover: "#ec4899",
      navGradFrom: "rgba(244, 63, 94, 0.18)",
      navGradTo: "rgba(219, 39, 119, 0.08)",
    }
  ),
  createTheme(
    "basalt_amber",
    "Basalt Gold",
    "Сдержанный тёмный базальт с тёплым янтарно-золотым свечением",
    "Золото",
    {
      bg: "#080706",
      card: "#0f0d0b",
      accent: "#fbbf24",
      secondary: "#f97316",
    },
    {
      bgApp: "#080706",
      bgSidebar: "#0c0a09",
      bgCard: "#0f0d0b",
      bgCardAlt: "#0a0908",
      bgInput: "#0d0b09",
      borderCard: "rgba(161, 161, 170, 0.11)",
      colorAccent: "#fbbf24",
      colorAccentBorder: "rgba(251, 191, 36, 0.34)",
      colorAccentBg: "rgba(245, 158, 11, 0.14)",
      colorAccentGlow: "rgba(245, 158, 11, 0.30)",
      btnGradFrom: "#d97706",
      btnGradTo: "#ea580c",
      btnGradFromHover: "#f59e0b",
      btnGradToHover: "#f97316",
      navGradFrom: "rgba(245, 158, 11, 0.18)",
      navGradTo: "rgba(234, 88, 12, 0.08)",
    }
  ),
  createTheme(
    "alabaster_azure",
    "Alabaster Azure",
    "Чистый светлый алебастр с выразительными лазурно-синими акцентами",
    "Светлая",
    {
      bg: "#f4f6f9",
      card: "#ffffff",
      accent: "#0284c7",
      secondary: "#2563eb",
    },
    {
      bgApp: "#f4f6f9",
      bgSidebar: "#eaeef4",
      bgCard: "#ffffff",
      bgCardAlt: "#f8fafc",
      bgInput: "#eef2f7",
      borderCard: "rgba(148, 163, 184, 0.28)",
      colorAccent: "#0284c7",
      colorAccentBorder: "rgba(2, 132, 199, 0.38)",
      colorAccentBg: "rgba(2, 132, 199, 0.11)",
      colorAccentGlow: "rgba(2, 132, 199, 0.28)",
      btnGradFrom: "#0284c7",
      btnGradTo: "#2563eb",
      btnGradFromHover: "#0369a1",
      btnGradToHover: "#1d4ed8",
      navGradFrom: "rgba(2, 132, 199, 0.14)",
      navGradTo: "rgba(37, 99, 235, 0.06)",
    },
    true
  ),
  createTheme(
    "pearl_violet",
    "Pearl Lavender",
    "Светлый жемчужный фон с мягкими лавандово-фиолетовыми нотами",
    "Светлая",
    {
      bg: "#f5f4f8",
      card: "#ffffff",
      accent: "#7c3aed",
      secondary: "#4f46e5",
    },
    {
      bgApp: "#f5f4f8",
      bgSidebar: "#eceaf2",
      bgCard: "#ffffff",
      bgCardAlt: "#faf9fc",
      bgInput: "#f0edf6",
      borderCard: "rgba(148, 163, 184, 0.26)",
      colorAccent: "#7c3aed",
      colorAccentBorder: "rgba(124, 58, 237, 0.36)",
      colorAccentBg: "rgba(124, 58, 237, 0.11)",
      colorAccentGlow: "rgba(124, 58, 237, 0.26)",
      btnGradFrom: "#7c3aed",
      btnGradTo: "#4f46e5",
      btnGradFromHover: "#6d28d9",
      btnGradToHover: "#4338ca",
      navGradFrom: "rgba(124, 58, 237, 0.14)",
      navGradTo: "rgba(79, 70, 229, 0.06)",
    },
    true
  ),
  createTheme(
    "porcelain_emerald",
    "Porcelain Mint",
    "Лёгкий фарфоровый свет с освежающими нефритово-изумрудными акцентами",
    "Светлая",
    {
      bg: "#f3f7f5",
      card: "#ffffff",
      accent: "#059669",
      secondary: "#0d9488",
    },
    {
      bgApp: "#f3f7f5",
      bgSidebar: "#e8efec",
      bgCard: "#ffffff",
      bgCardAlt: "#f7fbf9",
      bgInput: "#ebf2ef",
      borderCard: "rgba(148, 163, 184, 0.28)",
      colorAccent: "#059669",
      colorAccentBorder: "rgba(5, 150, 105, 0.36)",
      colorAccentBg: "rgba(5, 150, 105, 0.11)",
      colorAccentGlow: "rgba(5, 150, 105, 0.26)",
      btnGradFrom: "#059669",
      btnGradTo: "#0d9488",
      btnGradFromHover: "#047857",
      btnGradToHover: "#0f766e",
      navGradFrom: "rgba(5, 150, 105, 0.14)",
      navGradTo: "rgba(13, 148, 136, 0.06)",
    },
    true
  ),
];

const LEGACY_THEME_MAP: Record<string, string> = {
  cyber_obsidian: "obsidian_cyan",
  cyber_midnight: "obsidian_cyan",
  midnight_ocean: "obsidian_cyan",
  matrix_neural: "carbon_emerald",
  synthwave_violet: "graphite_violet",
  cyberpunk_neon: "onyx_crimson",
  crimson_red: "onyx_crimson",
  solar_amber: "basalt_amber",
  nordic_frost: "alabaster_azure",
  cyber_quartz: "pearl_violet",
  monochrome_bw: "amoled_black",
  titanium_grey: "amoled_black",
};

export function resolveThemeId(themeId?: string | null): string {
  if (!themeId) return THEMES[0].id;
  if (THEMES.some((t) => t.id === themeId)) return themeId;
  return LEGACY_THEME_MAP[themeId] || THEMES[0].id;
}
