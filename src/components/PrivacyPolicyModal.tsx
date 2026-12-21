import React, { useEffect, useState } from "react";
import { ShieldCheck, X, ExternalLink } from "lucide-react";

interface PrivacySection {
  title: string;
  body: string[];
}

interface PrivacyDocument {
  title: string;
  subtitle: string;
  updated: string;
  developer: string;
  sections: PrivacySection[];
  footerNote: string;
  closeLabel: string;
  openGithubLabel: string;
}

const PRIVACY_DOCS: Record<"ru" | "en", PrivacyDocument> = {
  ru: {
    title: "Политика конфиденциальности",
    subtitle: "NeuroVeil VPN (Windows и Android)",
    updated: "Обновлено: 22 декабря 2026 г.",
    developer: "Разработчик: MoDiE Software",
    sections: [
      {
        title: "1. Отсутствие логов трафика (No-Logs)",
        body: [
          "При работе VPN-туннеля мы не собираем, не храним, не анализируем и не передаём третьим лицам историю посещённых сайтов, содержимое сетевого трафика, DNS-запросы, исходные IP-адреса и временные метки сессий на VPN-серверах.",
        ],
      },
      {
        title: "2. Локальные данные на вашем устройстве",
        body: [
          "Профили, ключи, правила маршрутизации и настройки интерфейса (state.json) хранятся исключительно локально на устройстве.",
          "При использовании «VPS Автодеплой / Управление VPS» SSH-подключение идёт напрямую к вашему серверу. Приватные SSH-ключи на Windows шифруются через Windows DPAPI, а отпечатки хостов сохраняются локально (ssh_known_hosts.json).",
          "Опциональная пассивная диагностика (telemetry_history.json) и журнал ядра (singbox.log) хранятся только локально, никогда не отправляются разработчику и могут быть отключены или очищены в настройках в любой момент.",
        ],
      },
      {
        title: "3. Данные подписки NeuroVeil Premium",
        body: [
          "При активации подписки Premium клиент передаёт на сервер подписок только минимально необходимые технические данные: ключ подписки (NV-PREM-...), обезличенный SHA-256 идентификатор устройства (device_id) для контроля лимита устройств, техническое название устройства (device_name), тариф и срок действия.",
          "Оплата обрабатывается сторонними платёжными провайдерами — MoDiE Software не получает и не хранит данные банковских карт или кошельков.",
        ],
      },
      {
        title: "4. Системные разрешения и сетевые компоненты",
        body: [
          "Windows: режимы TUN (wintun.dll), WinpkFilter (ndisrd.sys) и System Proxy используются только для локальной маршрутизации трафика и автоматически сбрасываются при отключении VPN. Проверка конфликтующих VPN-клиентов выполняется только в оперативной памяти.",
          "Android: Android VpnService используется исключительно для зашифрованного туннеля и Split Tunneling. Список установленных приложений (QUERY_ALL_PACKAGES) читается только локально для выбора программ и никогда не отправляется наружу.",
        ],
      },
      {
        title: "5. Сторонние запросы",
        body: [
          "Приложение обращается к GitHub API только при проверке обновлений, загрузке ядра sing-box (Leadaxe/sing-box-lx) или опционального подписанного драйвера WinpkFilter (wiresock/ndisapi), а также к выбранным вами DNS-серверам (по умолчанию 1.1.1.1 / 77.88.8.8) и легковесной проверке пинга (cp.cloudflare.com/generate_204).",
        ],
      },
      {
        title: "6. Удаление данных и контакты",
        body: [
          "Локальные данные можно полностью удалить в «Настройки → Сброс данных» или удалив папку data/ (Windows) / данные приложения (Android). Удаление записи о подписке Premium можно запросить в поддержке.",
          "Поддержка в Telegram: t.me/neuroveil_support • Сообщество Discord: discord.gg/A2yFtWwXnu",
        ],
      },
    ],
    footerNote: "Полный текст документа также доступен в файлах PRIVACY_POLICY.md и PRIVACY_POLICY_EN.md.",
    closeLabel: "Закрыть",
    openGithubLabel: "Открыть на GitHub",
  },
  en: {
    title: "Privacy Policy",
    subtitle: "NeuroVeil VPN (Windows & Android)",
    updated: "Last Updated: December 22, 2026",
    developer: "Developer: MoDiE Software",
    sections: [
      {
        title: "1. Strict No-Logs Policy",
        body: [
          "While using a VPN tunnel, we do not collect, log, inspect, store, or share browsing history, network traffic contents, DNS queries, source IP addresses, or VPN session timestamps on VPN servers.",
        ],
      },
      {
        title: "2. Data Stored Locally on Your Device",
        body: [
          "Profiles, keys, routing rules, and interface preferences (state.json) are stored strictly locally on your device.",
          "When using VPS Auto-Deploy / VPS Admin, SSH connects directly from your device to your own server. Saved SSH private keys on Windows are encrypted via Windows DPAPI, and SSH host-key fingerprints are pinned locally (ssh_known_hosts.json).",
          "Optional passive diagnostics (telemetry_history.json) and core logs (singbox.log) remain strictly on-device, are never transmitted externally, and can be disabled or cleared in Settings at any time.",
        ],
      },
      {
        title: "3. NeuroVeil Premium Subscription Data",
        body: [
          "When activating a Premium subscription, the client exchanges only the minimum technical data required: subscription key (NV-PREM-...), an anonymized SHA-256 device identifier (device_id) solely to enforce device limits, a technical device label (device_name), plan tier, and expiration date.",
          "Payments are processed by third-party payment providers. MoDiE Software never receives or stores bank card numbers or wallet credentials.",
        ],
      },
      {
        title: "4. System Permissions & Network Components",
        body: [
          "Windows: TUN mode (wintun.dll), WinpkFilter (ndisrd.sys), and System Proxy are used solely to route user-selected traffic and are automatically restored on disconnect. Third-party VPN conflict checks run strictly in local memory.",
          "Android: Android VpnService is used exclusively to establish an encrypted tunnel and Split Tunneling. The installed apps list (QUERY_ALL_PACKAGES) is read strictly on-device for app filtering and is never uploaded.",
        ],
      },
      {
        title: "5. External Requests",
        body: [
          "The app contacts GitHub API only when checking for updates, downloading the sing-box core (Leadaxe/sing-box-lx), or optionally downloading the signed WinpkFilter driver (wiresock/ndisapi), plus user-configured DNS servers (default 1.1.1.1 / 77.88.8.8) and lightweight connectivity probes (cp.cloudflare.com/generate_204).",
        ],
      },
      {
        title: "6. Data Deletion & Contact",
        body: [
          "You can delete all local data at any time via Settings → Reset Data or by removing the data/ folder (Windows) / clearing app data (Android). To request deletion of a Premium subscription record, contact support.",
          "Telegram Support: t.me/neuroveil_support • Discord Community: discord.gg/A2yFtWwXnu",
        ],
      },
    ],
    footerNote: "Full text is also bundled in PRIVACY_POLICY.md and PRIVACY_POLICY_EN.md.",
    closeLabel: "Close",
    openGithubLabel: "Open on GitHub",
  },
};

interface PrivacyPolicyModalProps {
  open: boolean;
  initialLang: "ru" | "en";
  isLightTheme: boolean;
  onClose: () => void;
  onOpenExternalUrl: (url: string) => void;
}

export const PrivacyPolicyModal: React.FC<PrivacyPolicyModalProps> = ({
  open,
  initialLang,
  isLightTheme,
  onClose,
  onOpenExternalUrl,
}) => {
  const [docLang, setDocLang] = useState<"ru" | "en">(initialLang);

  useEffect(() => {
    if (open) {
      setDocLang(initialLang);
    }
  }, [open, initialLang]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const doc = PRIVACY_DOCS[docLang];
  const githubDocUrl =
    docLang === "en"
      ? "https://github.com/lllPredatorlll/NeuroVeil-VPN/blob/main/PRIVACY_POLICY_EN.md"
      : "https://github.com/lllPredatorlll/NeuroVeil-VPN/blob/main/PRIVACY_POLICY.md";

  return (
    <div
      className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-3 animate-fade-in"
      onClick={onClose}
    >
      <div
        className={`w-full max-w-lg max-h-[88vh] rounded-2xl border shadow-2xl flex flex-col overflow-hidden ${
          isLightTheme
            ? "bg-white border-slate-200 text-slate-900"
            : "bg-[#0d1322] border-white/15 text-slate-100"
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div
          className={`px-4 py-3 border-b flex items-center justify-between gap-2 shrink-0 ${
            isLightTheme ? "border-slate-200 bg-slate-50" : "border-white/10 bg-black/25"
          }`}
        >
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-emerald-500/15 flex items-center justify-center shrink-0">
              <ShieldCheck className="w-4 h-4 text-emerald-400" />
            </div>
            <div className="min-w-0">
              <h3 className={`text-sm font-bold truncate ${isLightTheme ? "text-slate-900" : "text-white"}`}>
                {doc.title}
              </h3>
              <p className="text-[10.5px] text-slate-400 truncate">
                {doc.subtitle} • {doc.updated}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-1.5 shrink-0">
            <div
              className={`flex items-center p-0.5 rounded-lg border text-[10px] font-bold ${
                isLightTheme ? "bg-slate-200/80 border-slate-300" : "bg-black/40 border-white/10"
              }`}
            >
              <button
                type="button"
                onClick={() => setDocLang("ru")}
                className={`px-2 py-0.5 rounded-md transition cursor-pointer ${
                  docLang === "ru"
                    ? "bg-cyan-600 text-white keep-white"
                    : isLightTheme
                    ? "text-slate-600 hover:text-slate-900"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                RU
              </button>
              <button
                type="button"
                onClick={() => setDocLang("en")}
                className={`px-2 py-0.5 rounded-md transition cursor-pointer ${
                  docLang === "en"
                    ? "bg-cyan-600 text-white keep-white"
                    : isLightTheme
                    ? "text-slate-600 hover:text-slate-900"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                EN
              </button>
            </div>
            <button
              type="button"
              onClick={onClose}
              className={`w-7 h-7 rounded-lg flex items-center justify-center transition cursor-pointer ${
                isLightTheme
                  ? "text-slate-500 hover:bg-slate-200 hover:text-slate-900"
                  : "text-slate-400 hover:bg-white/10 hover:text-white"
              }`}
              title={doc.closeLabel}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-4 space-y-3 text-xs leading-relaxed">
          <div
            className={`px-3 py-2 rounded-xl border text-[11px] flex items-center justify-between gap-2 ${
              isLightTheme
                ? "bg-emerald-50 border-emerald-200 text-emerald-800"
                : "bg-emerald-500/10 border-emerald-500/25 text-emerald-200"
            }`}
          >
            <span className="font-semibold">{doc.developer}</span>
            <span className="font-mono text-[10px] opacity-85">No-Logs • Local-First</span>
          </div>

          {doc.sections.map((section) => (
            <div
              key={section.title}
              className={`p-3 rounded-xl border space-y-1.5 ${
                isLightTheme
                  ? "bg-slate-50/90 border-slate-200/80"
                  : "bg-white/[0.03] border-white/8"
              }`}
            >
              <h4
                className={`text-xs font-bold ${
                  isLightTheme ? "text-slate-900" : "text-white"
                }`}
              >
                {section.title}
              </h4>
              {section.body.map((para, idx) => (
                <p
                  key={idx}
                  className={`text-[11px] leading-relaxed ${
                    isLightTheme ? "text-slate-700" : "text-slate-300"
                  }`}
                >
                  {para}
                </p>
              ))}
            </div>
          ))}

          <p className="text-[10px] text-slate-400 pt-0.5">{doc.footerNote}</p>
        </div>

        {/* Footer */}
        <div
          className={`px-4 py-2.5 border-t flex items-center justify-between gap-2 shrink-0 ${
            isLightTheme ? "border-slate-200 bg-slate-50" : "border-white/10 bg-black/25"
          }`}
        >
          <button
            type="button"
            onClick={() => onOpenExternalUrl(githubDocUrl)}
            className={`h-8 px-3 rounded-xl text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer ${
              isLightTheme
                ? "bg-slate-200/80 hover:bg-slate-300/80 text-slate-800"
                : "nv-tonal-btn text-cyan-300 hover:text-cyan-200"
            }`}
          >
            <ExternalLink className="w-3.5 h-3.5" />
            {doc.openGithubLabel}
          </button>
          <button
            type="button"
            onClick={onClose}
            className="h-8 px-4 rounded-xl bg-cyan-600 hover:bg-cyan-500 text-white text-[11px] font-semibold transition cursor-pointer keep-white"
          >
            {doc.closeLabel}
          </button>
        </div>
      </div>
    </div>
  );
};
