<div align="center">
  <img src="./src/assets/app-icon.png" alt="NeuroVeil VPN" width="112" height="112" />

  <h1>NeuroVeil VPN</h1>

  <p>
    <strong>Современный кроссплатформенный VPN-клиент с нативным перехватом по процессам, 8 протоколами шифрования, встроенным обходом РФ и автодеплоем VPS в 1 клик</strong>
  </p>

  <p>
    <img src="https://img.shields.io/badge/version-2.5.0-f59e0b?style=flat-square" alt="Version 2.5.0" />
    <img src="https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Android%20ARM64-10b981?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/stack-Tauri%20v2%20%2B%20Rust%20%2B%20React-f97316?style=flat-square" alt="Tech Stack" />
    <img src="https://img.shields.io/badge/core-sing--box%20%2B%20veil--proto-8b5cf6?style=flat-square" alt="Core" />
  </p>

  <p>
    <a href="https://neuroveil.net">Официальный сайт</a> •
    <a href="https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/latest">Скачать релиз</a> •
    <a href="./ARCHITECTURE.md">Архитектура и технологии</a> •
    <a href="./PRIVACY_POLICY.md">Политика конфиденциальности (RU)</a> •
    <a href="./PRIVACY_POLICY_EN.md">Privacy Policy (EN)</a> •
    <a href="https://discord.gg/A2yFtWwXnu">Discord</a>
  </p>
</div>

---

## О проекте

**NeuroVeil VPN** (разработчик — **MoDiE Software**) — быстрый и защищённый VPN-клиент для **Windows (x64)** и **Android (ARM64)** на базе **Tauri v2 (Rust + React + TypeScript)**.

Приложение объединяет передовое прокси-ядро `sing-box-lx` (`libbox` на Android), собственный протокольный стек `veil-proto`, встроенный нативный Rust-движок **WinpkFilter** с фоновым сокет-маппером и защитой от утечек IPv6, гибкое раздельное туннелирование «на лету» со встроенным обходом ресурсов РФ, экспорт/импорт пресетов, диагностику в 1 клик и модуль автоматического развёртывания собственных VPS-серверов по SSH.

---

## Ключевые возможности

### 8 поддерживаемых протоколов
| Протокол | Транспорт / Механика | Особенности |
|---|---|---|
| **Veil Hybrid** | QUIC / HTTP3 (BBR) + авто-фоллбэк TLS 1.3 H2 | Фирменный протокол `veil-proto`: RFC 9221 UDP Datagram (вкл. single-port `>MTU`), неблокирующий UDP DNS, in-place деобфускация, HMAC anti-replay, умный паддинг (Anti-TLS-in-TLS) и HTTPS-фасад |
| **Obscure Stealth** | TLS 1.3 HTTP/2 • Split-HTTP (<10 КБ) • CDN Relay | Защищённый TCP/HTTPS-транспорт для мобильных и корпоративных сетей с мгновенным закрытием зависших потоков и поддержкой CDN Relay |
| **Enigma v2 «Hydra»** | Multi-Port TLS 1.3 / HTTP2 (`.nvkey`) | Пул параллельных соединений, ротация портов (`443, 8443, 2053, 2083, 2087, 2096`) и HTTP Relay |
| **AWG + VLESS Reality** | Двухслойный гибрид (`detour`) | Инкапсуляция AmneziaWG / WireGuard внутри TLS 1.3 VLESS Reality (`xtls-rprx-vision` + `xudp`) |
| **AmneziaWG 3.1 / 2.0** | UDP + ChaCha20 HPK | Рандомизация заголовков `H1–H4`, сдвиги `S1–S4`, мусорные пакеты `Jc`, ротация `ListenPort` |
| **VLESS Reality** | TCP / TLS 1.3 (`xtls-rprx-vision`) | Маскировка под браузер Chrome (uTLS) без покупки собственного домена |
| **Hysteria 2** | UDP QUIC + Salamander | Контроль перегрузок Brutal/BBR и Port Hopping для каналов с потерями |
| **WireGuard** | UDP (Noise / ChaCha20) | Классический лёгкий и высокоскоростной UDP-туннель для сетей без жёсткой фильтрации |

### 3 режима перехвата трафика (Windows) + Android VpnService
- **WinpkFilter (встроенный нативный Rust-движок):** прямой Win32 IOCTL-клиент к драйверу `\\.\NDISRD` (без ProxiFyre и сторонних DLL).
  - Вынесенный фоновый сокет-маппер (`nv-wpf-proc-refresh`) без задержек на пакетном пути.
  - Работает в режимах **«Только выбранное»** и **«Весь трафик»**, поддерживает динамическое сопоставление по папкам (в том числе для игр с античитами) и наследование дочерних процессов.
  - Встроенный **IPv6 Shield** блокирует утечки IPv6-трафика мимо туннеля.
  - Мгновенное переключение пресетов маршрутизации «на лету» без разрыва соединения.
  - Официальный подписанный MSI-драйвер устанавливается в 1 клик прямо из приложения с проверкой SHA-256.
- **TUN-режим (`wintun.dll`, стек `mixed`):** системный L3-интерфейс (TCP через ядро Windows, Full Cone UDP через gVisor), обход LAN, корректная обработка IPv6 DNS и опциональный **Kill Switch**.
- **System Proxy:** лёгкий режим без прав администратора (`127.0.0.1:2080`).
- **Android:** нативный `Android VpnService` на встроенном ядре `libbox`, надёжное раздельное туннелирование по приложениям, корректная очистка сервиса при обновлении поверх установленной версии, QR-сканер, плитка быстрых настроек (Quick Settings Tile) и **fail-closed проверка SHA-256** при автообновлении APK.

### Раздельное туннелирование, обход РФ и пресеты
- **Встроенный обход сайтов и IP РФ:** российский трафик можно автоматически направлять напрямую без ручного ведения списков.
- Два гибких режима с расширенным редактором правил и исключений:
  - **«Только выбранное через VPN»** — в туннель идут только выбранные программы, домены и IP, с поддержкой прямых исключений внутри проксируемых браузеров.
  - **«Весь трафик через VPN»** — весь трафик идёт через VPN с исключениями по приложениям, доменам и IP.
- **Применение правил «на лету»:** атомарное обновление `rule_set` без разрыва активного подключения.
- **Умные пресеты маршрутизации:** переключение в 1 клик с главной панели, автоматическая дедупликация и нормализация правил, **экспорт и импорт** (`nvpreset://` через буфер обмена или `.nvpreset`-файл) и защита от случайного удаления.

### Подписки Premium и автодеплой собственного VPS
- **NeuroVeil Premium:** выделенные серверы, QR-коды для быстрого переноса подписки на другие устройства, отправка дубликата ключа на e-mail и надёжное хранение данных активного заказа в зашифрованном хранилище.
- **Свой VPS в 1 клик:** автоматическая установка протоколов, фаервола **UFW** и выпуск клиентских ключей (IPv4/IPv6, `.conf`, `.nvkey`, QR) по SSH — напрямую или через активный VPN-туннель.
- **Управление VPS:** серверная фильтрация (`ipset` + `iptables`/`ip6tables` + синхронизация `--block-ru`), live-мониторинг (1 щадящая SSH-сессия), аудит SSH-входов и отключение `qemu-guest-agent`.

### Интерфейс, диагностика и безопасность
- **Темы оформления:** `Pure AMOLED Black`, `Crystal Acrylic` (живой Windows Acrylic на ПК) и светлая `Alabaster Azure` (на Android — тёмная, светлая и системная «Авто»).
- **Модульный и быстрый UI:** разделение кода на лениво загружаемые чанки (`React.lazy` + `Suspense`), адаптивная приостановка фонового опроса при скрытом окне, запоминание позиции окна и боковой панели, интерактивное обучение (Onboarding Tour) и встроенный Speedtest.
- **Диагностика для поддержки (1 клик):** сбор структурированного отчёта о состоянии сети и клиента с автоматическим редактированием (маскировкой) ключей, токенов, e-mail, локальных путей и публичных IP-адресов.
- **Безопасность:** строгий принцип **No-Logs**, локальное шифрование SSH-ключей, секретов подписок и ожидающих заказов средствами **Windows DPAPI**, **TOFU-пиннинг** SSH-ключей (`ssh_known_hosts.json`), строгий **CSP**, **Kill Switch**, **Cloudflare DoH**, **IPv6 Shield**, 3-шаговая проверка ключей и детектор конфликтующих VPN-клиентов.
- **Обновления:** проверка обновлений с GitHub Releases с верификацией целостности (SHA-256), ручная и автоматическая установка в 1 клик.

---

## Установка

Готовые сборки доступны на странице [**GitHub Releases**](https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/latest) и на сайте [**neuroveil.net**](https://neuroveil.net):

- **Windows (x64):**
  - `NeuroVeil-VPN-*-setup.exe` — NSIS-установщик (рекомендуемый способ).
  - `NeuroVeil.exe` — портативная версия (работает без установки).
- **Android (ARM64):**
  - `NeuroVeil-VPN-*-arm64.apk`.
- **Linux VPS (amd64):**
  - `neuroveil-veil-srv-linux-amd64` — статический серверный бинарник для протоколов Veil и Obscure.

---

## Сборка из исходников

### Требования
- **Node.js** 20+ и **npm**
- **Rust** (`rustup`, stable toolchain 1.80+)
- **Windows:** Visual Studio Build Tools (C++ workload) и WebView2 Runtime
- **Android (опционально):** Android SDK + NDK 27 + `aarch64-linux-android` target

### Команды сборки и проверки (Windows / PowerShell)

```powershell
# Установка зависимостей фронтенда
npm install

# Проверка типов и сборка фронтенда (TypeScript + Vite)
npm run build

# Проверка Rust-бэкенда
cargo check --manifest-path src-tauri\Cargo.toml --all-targets

# Запуск тестов протоколов veil-proto
cargo test --manifest-path src-tauri\veil-proto\Cargo.toml

# Автономный тест структур IOCTL драйвера WinpkFilter
rustc --edition 2021 --test src-tauri\src\winpkfilter_drv.rs -o $env:TEMP\wpf_test.exe; & $env:TEMP\wpf_test.exe

# Локальная релизная сборка Windows .exe (без установщика)
.\node_modules\.bin\tauri.cmd build --no-bundle

# Полная сборка с NSIS-установщиком
.\node_modules\.bin\tauri.cmd build
```

Готовый исполняемый файл будет собран в `src-tauri\target\release\neuroveil-vpn-v2.exe`.

---

## Структура проекта

```text
NeuroVeil-VPN/
├── .github/workflows/          # CI preflight-проверки (ci.yml) и автосборка релизов (release.yml)
├── src/                        # Фронтенд (React 18 + TypeScript + Tailwind CSS + Vite code-splitting)
│   ├── App.tsx                 # Корневой интерфейс и оркестрация состояния
│   ├── components/             # Ленивые вкладки и окна: SettingsTab, PremiumTab, AboutTab,
│   │                           # VpsAdminPopup, RoutingRulesPopup, EditProfilePopup, SpeedtestPopup,
│   │                           # LogsPopup, QrPopup, OnboardingTour, LazyErrorBoundary и др.
│   ├── themes.ts               # Темы оформления (AMOLED, Crystal Acrylic, Alabaster Azure)
│   ├── locales.ts              # Локализация интерфейса (RU / EN)
│   └── types.ts                # TypeScript-модели
├── src-tauri/                  # Нативный Rust-бэкенд (Tauri v2)
│   ├── src/
│   │   ├── lib.rs              # Регистрация команд Tauri, жизненный цикл приложения и туннелей
│   │   ├── singbox.rs          # Генератор конфигураций, встроенного обхода РФ и динамических rule_set
│   │   ├── winpkfilter*.rs     # Встроенный Rust-движок WinpkFilter (\\.\NDISRD, фоновый маппер, IPv6 Shield)
│   │   ├── ssh_deployer.rs     # Автодеплой и управление VPS по SSH (+ TOFU-пиннинг)
│   │   ├── vps_commands.rs     # Tauri-команды VPS и аудита сервера
│   │   ├── profiles.rs         # Импорт, проверка и управление профилями подключений
│   │   ├── premium.rs          # Клиент Premium API и жизненный цикл подписок/заказов
│   │   ├── backup.rs           # Экспорт/импорт пресетов маршрутизации (.nvpreset / nvpreset://) и резервных копий
│   │   ├── diagnostics.rs      # Диагностический отчёт в 1 клик с маскировкой чувствительных данных
│   │   ├── updater.rs          # Проверка и установка обновлений (GitHub Releases + SHA-256)
│   │   ├── state_crypto.rs     # Шифрование локальных секретов средствами Windows DPAPI
│   │   ├── desktop_window.rs   # Управление окнами Windows, системным треем и Acrylic
│   │   ├── android_vpn.rs      # Мост с Android VpnService и libbox
│   │   └── models.rs           # Модели данных, нормализация и дедупликация правил
│   └── veil-proto/             # Rust-крейт протоколов Veil Hybrid и Obscure Stealth (+ сервер)
├── ARCHITECTURE.md             # Подробное описание архитектуры и технологий
├── PRIVACY_POLICY.md           # Политика конфиденциальности (RU)
└── PRIVACY_POLICY_EN.md        # Privacy Policy (EN)
```

---

## Документация и контакты

- **Официальный сайт:** [neuroveil.net](https://neuroveil.net)
- **Подробная архитектура и принцип работы:** [ARCHITECTURE.md](./ARCHITECTURE.md)
- **Политика конфиденциальности:** [Русский](./PRIVACY_POLICY.md) | [English](./PRIVACY_POLICY_EN.md)
- **Лицензия:** [LICENSE](./LICENSE) *(Source-Available — только личное некоммерческое использование, модификация и коммерческое использование запрещены)*
- **Discord-сообщество:** [discord.gg/A2yFtWwXnu](https://discord.gg/A2yFtWwXnu)
- **Разработчик:** MoDiE Software
