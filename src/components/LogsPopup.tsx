import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, ClipboardCheck, FileDown, Terminal } from "lucide-react";
import { VpnStatus } from "../types";

export interface LogsPopupProps {
  status: VpnStatus;
  coreLogEndRef: React.RefObject<HTMLDivElement>;
  onExportCoreLogs: () => void;
  onClose: () => void;
}

export const LogsPopup: React.FC<LogsPopupProps> = ({
  status,
  coreLogEndRef,
  onExportCoreLogs,
  onClose,
}) => {
  const [diagCopied, setDiagCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    coreLogEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [coreLogEndRef, status.log_seq ?? status.logs.length]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  const handleCopyDiagnostics = async () => {
    try {
      const report = await invoke<string>("build_support_diagnostics_report");
      await navigator.clipboard.writeText(report);
      setDiagCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setDiagCopied(false);
        copyTimerRef.current = null;
      }, 2400);
    } catch {}
  };

  return (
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
            onClick={() => void handleCopyDiagnostics()}
            title="Скопировать безопасный диагностический отчёт для поддержки (ключи и IP скрыты)"
            className={`px-2.5 py-1 rounded-lg border flex items-center gap-1 text-[11px] font-semibold transition cursor-pointer ${
              diagCopied
                ? "bg-emerald-500/20 border-emerald-500/40 text-emerald-300"
                : "bg-indigo-500/15 hover:bg-indigo-500/25 border-indigo-500/30 text-indigo-300"
            }`}
          >
            {diagCopied ? <Check className="w-3.5 h-3.5" /> : <ClipboardCheck className="w-3.5 h-3.5" />}
            {diagCopied ? "Скопировано!" : "Для поддержки"}
          </button>
          <button
            type="button"
            onClick={onExportCoreLogs}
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
          onClick={onClose}
          className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 transition cursor-pointer"
        >
          Закрыть окно
        </button>
      </div>
    </div>
  );
};
