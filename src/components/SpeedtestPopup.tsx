import React from "react";
import {
  Activity,
  AlertTriangle,
  BarChart3,
  Check,
  Clock,
  Copy,
  Download,
  FileCode,
  FileDown,
  Gauge,
  Globe,
  MapPin,
  Play,
  Radio,
  RefreshCw,
  ShieldCheck,
  Square,
  Trash2,
  Upload,
  X,
  Zap,
} from "lucide-react";
import {
  SpeedTestProgressEvent,
  TelemetryReportResponse,
  VpnStatus,
} from "../types";
import {
  formatBpsToMbps,
  formatBytes,
  formatTelemetryDuration,
  formatTelemetryTime,
  isHydraProtocol,
} from "../utils/formatters";

export interface SpeedtestPopupProps {
  status: VpnStatus;
  speedTestRunning: boolean;
  speedTestUseVpn: boolean;
  speedTestData: SpeedTestProgressEvent | null;
  speedTestError: string | null;
  speedTestCopied: boolean;
  speedTestSubTab: "test" | "analytics";
  telemetryReport: TelemetryReportResponse | null;
  telemetryLoading: boolean;
  telemetryCopied: boolean;
  telemetryExportMsg: string | null;
  telemetryClearConfirm: boolean;
  setSpeedTestSubTab: (tab: "test" | "analytics") => void;
  setSpeedTestUseVpn: (useVpn: boolean) => void;
  setTelemetryExportMsg: (msg: string | null) => void;
  handleRunSpeedTest: (quickOnly?: boolean, overrideUseVpn?: boolean) => Promise<void>;
  handleStopSpeedTest: () => Promise<void>;
  handleCopySpeedTestReport: () => Promise<void>;
  loadTelemetryReport: (showSpinner?: boolean) => Promise<void>;
  handleTogglePassiveTelemetry: () => Promise<void>;
  handleClearTelemetry: () => Promise<void>;
  handleExportTelemetry: (format: "csv" | "json") => Promise<void>;
  handleCopyTelemetryComparison: () => Promise<void>;
  closePopupWindow: () => Promise<void>;
}

export const SpeedtestPopup: React.FC<SpeedtestPopupProps> = ({
  status,
  speedTestRunning,
  speedTestUseVpn,
  speedTestData,
  speedTestError,
  speedTestCopied,
  speedTestSubTab,
  telemetryReport,
  telemetryLoading,
  telemetryCopied,
  telemetryExportMsg,
  telemetryClearConfirm,
  setSpeedTestSubTab,
  setSpeedTestUseVpn,
  setTelemetryExportMsg,
  handleRunSpeedTest,
  handleStopSpeedTest,
  handleCopySpeedTestReport,
  loadTelemetryReport,
  handleTogglePassiveTelemetry,
  handleClearTelemetry,
  handleExportTelemetry,
  handleCopyTelemetryComparison,
  closePopupWindow,
}) => {
  return (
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
  );
};
