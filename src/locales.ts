export type Language = "ru" | "en";

export interface Translations {
  // Navigation
  navPremium: string;
  navDashboard: string;
  navVps: string;
  navProfiles: string;
  navRouting: string;
  navSettings: string;
  navAbout: string;
  navSpeedtest: string;
  navCore: string;
  sidebarExpand: string;
  sidebarCollapse: string;
  coreInstalled: string;
  coreRequired: string;

  // Window Controls
  minimize: string;
  close: string;

  // Settings Sections
  settingsTitle: string;
  settingsSubtitle: string;
  themesSectionTitle: string;
  themesSectionSubtitle: string;
  activeTheme: string;
  applyTheme: string;
  themeSelected: string;

  // System Settings Section
  systemSectionTitle: string;
  systemSectionSubtitle: string;
  autostartTitle: string;
  autostartDesc: string;
  startMinimizedTitle: string;
  startMinimizedDesc: string;
  closeToTrayTitle: string;
  closeToTrayDesc: string;
  autoConnectTitle: string;
  autoConnectDesc: string;

  // Language Section
  languageSectionTitle: string;
  languageSectionSubtitle: string;
  langRu: string;
  langEn: string;

  // Core Section
  coreSectionTitle: string;
  coreSectionSubtitle: string;
  coreVersionLabel: string;
  coreDriverLabel: string;
  reinstallCoreBtn: string;
  clearLogsBtn: string;
}

export const LOCALES: Record<Language, Translations> = {
  ru: {
    navPremium: "Премиум",
    navDashboard: "Подключение",
    navVps: "VPS Автодеплой",
    navProfiles: "Ключи",
    navRouting: "Туннелирование",
    navSettings: "Настройки",
    navAbout: "О программе",
    navSpeedtest: "Тест скорости",
    navCore: "Ядро sing-box",
    sidebarExpand: "Развернуть меню",
    sidebarCollapse: "Свернуть меню",
    coreInstalled: "Готово",
    coreRequired: "Не скачано",

    minimize: "Свернуть",
    close: "Закрыть (в трей)",

    settingsTitle: "Настройки приложения и внешний вид",
    settingsSubtitle: "Настройте автозапуск, системный трей, темы оформления и язык интерфейса NeuroVeil VPN.",
    themesSectionTitle: "Темы оформления и цветовая гамма",
    themesSectionSubtitle: "Мгновенно меняет цветовую палитру, акценты, карточки и стиль окон клиента",
    activeTheme: "Активна",
    applyTheme: "Применить тему",
    themeSelected: "Выбрана",

    systemSectionTitle: "Автозапуск и поведение в системе",
    systemSectionSubtitle: "Параметры запуска вместе с Windows, системный трей и автоматическое подключение",
    autostartTitle: "Автозапуск при старте Windows",
    autostartDesc: "Запускать NeuroVeil VPN автоматически при входе в систему через планировщик задач",
    startMinimizedTitle: "Запускать свернутым в трей",
    startMinimizedDesc: "При старте системы не открывать главное окно, а работать в фоновом режиме в трее",
    closeToTrayTitle: "Сворачивать в трей при закрытии (✕)",
    closeToTrayDesc: "При нажатии на крестик окно скрывается в трей и VPN продолжает работать",
    autoConnectTitle: "Автоподключение к VPN при запуске",
    autoConnectDesc: "Автоматически поднимать VPN-соединение к активному профилю сразу после старта",

    languageSectionTitle: "Язык интерфейса (Language)",
    languageSectionSubtitle: "Выберите предпочитаемый язык для меню, кнопок и уведомлений приложения",
    langRu: "Русский (Russian)",
    langEn: "English (Английский)",

    coreSectionTitle: "Системные службы и компоненты ядра",
    coreSectionSubtitle: "Управление исполняемым файлом sing-box и драйвером сетевого адаптера WinTun",
    coreVersionLabel: "Версия ядра sing-box:",
    coreDriverLabel: "Драйвер виртуального адаптера:",
    reinstallCoreBtn: "Переустановить / Обновить sing-box",
    clearLogsBtn: "Очистить журнал",
  },
  en: {
    navPremium: "Premium",
    navDashboard: "Connection",
    navVps: "VPS Auto-deploy",
    navProfiles: "Keys",
    navRouting: "Split Tunneling",
    navSettings: "Settings",
    navAbout: "About NeuroVeil",
    navSpeedtest: "Speed Test",
    navCore: "sing-box Core",
    sidebarExpand: "Expand menu",
    sidebarCollapse: "Collapse menu",
    coreInstalled: "Ready",
    coreRequired: "Not Installed",

    minimize: "Minimize",
    close: "Close (to Tray)",

    settingsTitle: "Application Settings & Appearance",
    settingsSubtitle: "Configure autostart, system tray, visual themes and interface language of NeuroVeil VPN.",
    themesSectionTitle: "Visual Themes & Color Palette",
    themesSectionSubtitle: "Instantly switches color palette, accent highlights, cards and window style",
    activeTheme: "Active",
    applyTheme: "Apply Theme",
    themeSelected: "Selected",

    systemSectionTitle: "Autostart & System Behavior",
    systemSectionSubtitle: "Windows startup parameters, system tray minimization and auto-connection",
    autostartTitle: "Start with Windows",
    autostartDesc: "Launch NeuroVeil VPN automatically on user logon via Windows Task Scheduler",
    startMinimizedTitle: "Start Minimized to System Tray",
    startMinimizedDesc: "Run in the background in system tray without opening the main window on boot",
    closeToTrayTitle: "Minimize to Tray on Close (✕)",
    closeToTrayDesc: "Clicking the close button hides window into system tray while VPN stays active",
    autoConnectTitle: "Auto-connect to VPN on Launch",
    autoConnectDesc: "Automatically establish VPN tunnel to the active profile immediately after launch",

    languageSectionTitle: "Interface Language",
    languageSectionSubtitle: "Select your preferred language for menus, buttons and notifications",
    langRu: "Русский (Russian)",
    langEn: "English (US)",

    coreSectionTitle: "System Services & Core Components",
    coreSectionSubtitle: "Manage sing-box executable binary and WinTun virtual network adapter",
    coreVersionLabel: "sing-box Core Version:",
    coreDriverLabel: "Virtual Adapter Driver:",
    reinstallCoreBtn: "Reinstall / Update sing-box",
    clearLogsBtn: "Clear Log History",
  },
};
