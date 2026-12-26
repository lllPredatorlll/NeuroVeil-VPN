<div align="center">
  <img src="./src/assets/app-icon.png" alt="NeuroVeil VPN" width="112" height="112" />

  <h1>NeuroVeil VPN</h1>

  <p>
    <strong>Современный кроссплатформенный VPN-клиент с нативным перехватом по процессам, 8 протоколами шифрования и автодеплоем VPS в 1 клик</strong>
  </p>

  <p>
    <img src="https://img.shields.io/badge/version-2.4.4-0ea5e9?style=flat-square" alt="Version 2.4.4" />
    <img src="https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Android%20ARM64-10b981?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/stack-Tauri%20v2%20%2B%20Rust%20%2B%20React-f97316?style=flat-square" alt="Tech Stack" />
    <img src="https://img.shields.io/badge/core-sing--box%20%2B%20veil--proto-8b5cf6?style=flat-square" alt="Core" />
  </p>

  <p>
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

Приложение объединяет передовое прокси-ядро `sing-box-lx` (`libbox` на Android), собственный протокольный стек `veil-proto`, встроенный нативный Rust-движок **WinpkFilter** для перехвата трафика строго выбранных программ, гибкое раздельное туннелирование «на лету» и модуль автоматического развёртывания собственных VPS-серверов по SSH.

---

## Ключевые возможности

### 8 поддерживаемых протоколов
| Протокол | Транспорт / Механика | Особенности |
|---|---|---|
| **Veil Hybrid** | QUIC / HTTP3 (BBR) + авто-фоллбэк TLS 1.3 H2 | Фирменный протокол `veil-proto`: RFC 9221 UDP Datagram, HMAC anti-replay, умный паддинг (Anti-TLS-in-TLS) и HTTPS-фасад |
| **Obscure Stealth** | TLS 1.3 HTTP/2 • Split-HTTP (<10 КБ) • CDN Relay | Защищённый TCP/HTTPS-транспорт для мобильных и корпоративных сетей с поддержкой CDN Relay |
| **Enigma v2 «Hydra»** | Multi-Port TLS 1.3 / HTTP2 (`.nvkey`) | Пул параллельных соединений, ротация портов (`443, 8443, 2053, 2083, 2087, 2096`) и HTTP Relay |
| **AWG + VLESS Reality** | Двухслойный гибрид (`detour`) | Инкапсуляция AmneziaWG / WireGuard внутри TLS 1.3 VLESS Reality (`xtls-rprx-vision` + `xudp`) |
| **AmneziaWG 3.1 / 2.0** | UDP + ChaCha20 HPK | Рандомизация заголовков `H1–H4`, сдвиги `S1–S4`, мусорные пакеты `Jc`, ротация `ListenPort` |
| **VLESS Reality** | TCP / TLS 1.3 (`xtls-rprx-vision`) | Маскировка под браузер Chrome (uTLS) без покупки собственного домена |
| **Hysteria 2** | UDP QUIC + Salamander | Контроль перегрузок Brutal/BBR и Port Hopping для каналов с потерями |
| **WireGuard** | UDP (Noise / ChaCha20) | Классический лёгкий и высокоскоростной UDP-туннель для сетей без жёсткой фильтрации |

### 3 режима перехвата трафика (Windows) + Android VpnService
- **WinpkFilter (встроенный Rust-движок):** прямой Win32 IOCTL-клиент к драйверу `\\.\NDISRD` (без ProxiFyre и сторонних DLL). В VPN идёт только исходящий трафик выбранных `.exe` (TCP + UDP + наследование дочерних процессов), а все остальные программы и игры работают на 100% напрямую в ядре Windows. Официальный подписанный MSI-драйвер устанавливается в 1 клик прямо из приложения (с проверкой SHA-256).
- **TUN-режим (`wintun.dll`, стек `mixed`):** системный L3-интерфейс (TCP через ядро Windows, Full Cone UDP через gVisor), обход LAN и опциональный **Kill Switch**.
- **System Proxy:** лёгкий режим без прав администратора (`127.0.0.1:2080`).
- **Android:** нативный `Android VpnService` на встроенном ядре `libbox`, Split Tunneling по приложениям, QR-сканер, плитка быстрых настроек (Quick Settings Tile) и оптимизация фоновой работы.

### Раздельное туннелирование и предустановки
- Два гибких режима с расширенным редактором правил и исключений:
  - **«Только выбранное через VPN»** — в туннель идут только выбранные программы, домены и IP, с возможностью задавать прямые исключения (например, `.ru`-сайты внутри проксируемого браузера).
  - **«Весь трафик через VPN»** — весь трафик идёт через VPN с исключениями по приложениям, доменам и IP.
- **Применение правил «на лету»:** атомарное обновление `rule_set` без разрыва активного подключения.
- **Пресеты маршрутизации** — мгновенное переключение наборов правил с главной панели.

### Автодеплой и управление собственным VPS
- Установка протоколов, фаервола **UFW** и выпуск клиентских ключей (IPv4/IPv6, `.conf`, `.nvkey`, QR) в 1 клик — напрямую или через активный VPN-туннель.
- Управление фильтрацией на сервере (`ipset` + `iptables`/`ip6tables` + синхронизация `--block-ru` + список исключений).
- Live-мониторинг (1 щадящая SSH-сессия), аудит SSH-входов и отключение `qemu-guest-agent`.

### Интерфейс, удобство и безопасность
- **Темы оформления:** `Pure AMOLED Black`, `Crystal Acrylic` (живой Windows Acrylic без мерцания на ПК) и светлая `Alabaster Azure` (на Android — тёмная, светлая и системная «Авто»).
- **Умное окно и настройки:** фильтрация настроек по категориям, запоминание позиции окна и состояния боковой панели между запусками, плавные переходы разделов, интерактивное обучение (Onboarding Tour) и встроенный тест скорости (Speedtest + телеметрия).
- **Безопасность:** строгий принцип **No-Logs**, локальное шифрование SSH-ключей и секретов подписок средствами **Windows DPAPI**, **TOFU-пиннинг** SSH-ключей (`ssh_known_hosts.json`), строгий **CSP**, **Kill Switch**, **Cloudflare DoH**, **IPv6 Shield**, 3-шаговая проверка ключей и детектор конфликтующих VPN-клиентов.
- **Обновления:** проверка обновлений с GitHub Releases, ручная и автоматическая установка в 1 клик, настройки автопроверки и автообновления.

---

## Установка

Готовые сборки доступны на странице [**GitHub Releases**](https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/latest):

- **Windows (x64):**
  - Установщик NSIS (`NeuroVeil-VPN_*_x64-setup.exe`) — рекомендуемый способ.
  - Портативная версия (`NeuroVeil-VPN_*_portable.zip`) — работает без установки.
- **Android (ARM64):**
  - `NeuroVeil-VPN_*_arm64.apk`.

---

## Сборка из исходников

### Требования
- **Node.js** 20+ и **npm**
- **Rust** (`rustup`, stable toolchain 1.80+)
- **Windows:** Visual Studio Build Tools (C++ workload) и WebView2 Runtime
- **Android (опционально):** Android SDK + NDK 27 + `aarch64-linux-android` target

### Команды сборки (Windows / PowerShell)

```powershell
# Установка зависимостей фронтенда
npm install

# Проверка фронтенда (TypeScript + Vite)
npm run build

# Проверка Rust-бэкенда
cargo check --manifest-path src-tauri\Cargo.toml --all-targets

# Запуск тестов протоколов veil-proto
cargo test --manifest-path src-tauri\veil-proto\Cargo.toml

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
├── src/                        # Фронтенд (React 18 + TypeScript + Tailwind CSS)
│   ├── App.tsx                 # Основной интерфейс клиента
│   ├── components/             # Модальные окна, PremiumTab, TrafficStatsStrip, OnboardingTour и др.
│   ├── themes.ts               # Темы оформления (AMOLED, Crystal Acrylic, Alabaster Azure)
│   ├── locales.ts              # Локализация интерфейса (RU / EN)
│   └── types.ts                # TypeScript-модели
├── src-tauri/                  # Нативный Rust-бэкенд (Tauri v2)
│   ├── src/
│   │   ├── lib.rs              # Команды Tauri, управление окном, туннелями, DPAPI и обновлениями
│   │   ├── singbox.rs          # Генератор конфигураций и динамических rule_set для sing-box
│   │   ├── ssh_deployer.rs     # Автодеплой и управление VPS по SSH
│   │   ├── winpkfilter*.rs     # Встроенный нативный Rust-движок WinpkFilter (\\.\NDISRD)
│   │   └── models.rs           # Модели данных и настроек
│   └── veil-proto/             # Rust-крейт протоколов Veil Hybrid и Obscure Stealth (+ сервер)
├── ARCHITECTURE.md             # Подробное описание архитектуры и технологий
├── PRIVACY_POLICY.md           # Политика конфиденциальности (RU)
└── PRIVACY_POLICY_EN.md        # Privacy Policy (EN)
```

---

## Документация и контакты

- **Подробная архитектура и принцип работы:** [ARCHITECTURE.md](./ARCHITECTURE.md)
- **Политика конфиденциальности:** [Русский](./PRIVACY_POLICY.md) | [English](./PRIVACY_POLICY_EN.md)
- **Лицензия:** [LICENSE](./LICENSE) *(Source-Available — только личное некоммерческое использование, модификация и коммерческое использование запрещены)*
- **Discord-сообщество:** [discord.gg/A2yFtWwXnu](https://discord.gg/A2yFtWwXnu)
- **Разработчик:** MoDiE Software
