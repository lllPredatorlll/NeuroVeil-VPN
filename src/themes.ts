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
  isAcrylic?: boolean;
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
  isLight = false,
  isAcrylic = false
): Theme {
  return {
    id,
    name,
    description,
    badge,
    isLight,
    isAcrylic,
    preview,
    vars,
    styles: buildStyles(vars, isLight),
  };
}

export const THEMES: Theme[] = [
  createTheme(
    "amoled_black",
    "Pure AMOLED Black",
    "Идеально черный OLED-фон с платиновыми гранями и мягким белым свечением",
    "По умолчанию",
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
    "crystal_acrylic",
    "Crystal Acrylic",
    "Прозрачное тёмное дымчатое стекло в стиле Windows Acrylic",
    "Акрил",
    {
      bg: "rgba(0, 0, 0, 0.55)",
      card: "rgba(0, 0, 0, 0.35)",
      accent: "#f4f4f5",
      secondary: "#a1a1aa",
    },
    {
      bgApp: "rgba(0, 0, 0, 0.34)",
      bgSidebar: "rgba(0, 0, 0, 0.16)",
      bgCard: "rgba(0, 0, 0, 0.17)",
      bgCardAlt: "rgba(0, 0, 0, 0.13)",
      bgInput: "rgba(0, 0, 0, 0.15)",
      borderCard: "rgba(255, 255, 255, 0.08)",
      colorAccent: "#f4f4f5",
      colorAccentBorder: "rgba(255, 255, 255, 0.26)",
      colorAccentBg: "rgba(255, 255, 255, 0.10)",
      colorAccentGlow: "rgba(255, 255, 255, 0.20)",
      btnGradFrom: "#52525b",
      btnGradTo: "#27272a",
      btnGradFromHover: "#71717a",
      btnGradToHover: "#3f3f46",
      navGradFrom: "rgba(255, 255, 255, 0.16)",
      navGradTo: "rgba(255, 255, 255, 0.05)",
    },
    false,
    true
  ),
];

const LEGACY_THEME_MAP: Record<string, string> = {
  cyber_obsidian: "crystal_acrylic",
  cyber_midnight: "crystal_acrylic",
  midnight_ocean: "crystal_acrylic",
  obsidian_cyan: "crystal_acrylic",
  carbon_emerald: "amoled_black",
  graphite_violet: "crystal_acrylic",
  onyx_crimson: "amoled_black",
  basalt_amber: "amoled_black",
  matrix_neural: "amoled_black",
  synthwave_violet: "crystal_acrylic",
  cyberpunk_neon: "amoled_black",
  crimson_red: "amoled_black",
  solar_amber: "amoled_black",
  nordic_frost: "alabaster_azure",
  cyber_quartz: "alabaster_azure",
  pearl_violet: "alabaster_azure",
  porcelain_emerald: "alabaster_azure",
  monochrome_bw: "amoled_black",
  titanium_grey: "amoled_black",
};

export function resolveThemeId(themeId?: string | null): string {
  if (!themeId) return THEMES[0].id;
  if (THEMES.some((t) => t.id === themeId)) return themeId;
  return LEGACY_THEME_MAP[themeId] || THEMES[0].id;
}
