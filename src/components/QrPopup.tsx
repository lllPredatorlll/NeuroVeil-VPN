import React from "react";
import { Copy, FileDown, Smartphone } from "lucide-react";
import { VpnProfile } from "../types";
import {
  formatHostPort,
  isEnigmaKeybookProtocol,
  isHydraProtocol,
} from "../utils/formatters";
import {
  getProtocolMeta,
  getProtocolUriScheme,
} from "../utils/protocols";

export interface QrPopupProps {
  qrModalProfile: VpnProfile | null;
  qrDataUrl: string;
  profiles: VpnProfile[];
  onSelectProfileForQr: (profile: VpnProfile) => void;
  onCopyUri: (profile: VpnProfile) => void;
  onDownloadAwgConf: (profile: VpnProfile) => void;
  onExportEnigmaKeybook: (profile: VpnProfile) => void;
  onExportJson: (profile: VpnProfile) => void;
  onClose: () => void;
}

export const QrPopup: React.FC<QrPopupProps> = ({
  qrModalProfile,
  qrDataUrl,
  profiles,
  onSelectProfileForQr,
  onCopyUri,
  onDownloadAwgConf,
  onExportEnigmaKeybook,
  onExportJson,
  onClose,
}) => {
  return (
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
                      onClick={() => onSelectProfileForQr(alt)}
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
              onClick={() => onCopyUri(qrModalProfile)}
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
                onClick={() => onDownloadAwgConf(qrModalProfile)}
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
                onClick={() => onExportEnigmaKeybook(qrModalProfile)}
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
              onClick={() => onExportJson(qrModalProfile)}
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
          onClick={onClose}
          className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
        >
          Закрыть окно
        </button>
      </div>
    </div>
  );
};
