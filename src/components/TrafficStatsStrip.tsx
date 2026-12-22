import React, { useSyncExternalStore } from "react";
import { Activity, Download, Upload } from "lucide-react";

export interface LiveTrafficSnapshot {
  downSpeed: number;
  upSpeed: number;
  activeProfileId: string | null;
  activeDeltaBytes: number;
}

let currentSnapshot: LiveTrafficSnapshot = {
  downSpeed: 0,
  upSpeed: 0,
  activeProfileId: null,
  activeDeltaBytes: 0,
};

const listeners = new Set<() => void>();

export function getLiveTrafficSnapshot(): LiveTrafficSnapshot {
  return currentSnapshot;
}

export function publishTrafficSnapshot(next: LiveTrafficSnapshot): void {
  if (
    currentSnapshot.downSpeed === next.downSpeed &&
    currentSnapshot.upSpeed === next.upSpeed &&
    currentSnapshot.activeProfileId === next.activeProfileId &&
    currentSnapshot.activeDeltaBytes === next.activeDeltaBytes
  ) {
    return;
  }
  currentSnapshot = next;
  listeners.forEach((fn) => fn());
}

function subscribeTraffic(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

interface TrafficStatsStripProps {
  isLightTheme: boolean;
  selectedProfileId: string | null;
  selectedProfileBaseTotalBytes: number;
  formatBytes: (bytes: number) => string;
  onOpenLogs: () => void;
}

export const TrafficStatsStrip: React.FC<TrafficStatsStripProps> = React.memo(
  ({
    isLightTheme,
    selectedProfileId,
    selectedProfileBaseTotalBytes,
    formatBytes,
    onOpenLogs,
  }) => {
    const snap = useSyncExternalStore(
      subscribeTraffic,
      getLiveTrafficSnapshot,
      getLiveTrafficSnapshot
    );

    const extraBytes =
      selectedProfileId && snap.activeProfileId === selectedProfileId
        ? snap.activeDeltaBytes
        : 0;
    const totalBytes = selectedProfileBaseTotalBytes + extraBytes;

    return (
      <div
        style={{ contain: "layout style paint" }}
        className={`nv-stats-strip grid grid-cols-3 rounded-xl divide-x ${
          isLightTheme ? "divide-slate-300/60" : "divide-white/[0.06]"
        }`}
      >
        <div className="px-2.5 py-2 flex items-center gap-2 min-w-0">
          <Download className="w-3.5 h-3.5 text-cyan-400 shrink-0" />
          <div className="min-w-0">
            <div className="text-[8.5px] text-slate-400 uppercase tracking-wider leading-none">
              Входящий
            </div>
            <div className="text-[11px] font-bold text-white font-mono truncate mt-0.5 tabular-nums">
              {formatBytes(snap.downSpeed)}/с
            </div>
          </div>
        </div>

        <div className="px-2.5 py-2 flex items-center gap-2 min-w-0">
          <Upload className="w-3.5 h-3.5 text-indigo-400 shrink-0" />
          <div className="min-w-0">
            <div className="text-[8.5px] text-slate-400 uppercase tracking-wider leading-none">
              Исходящий
            </div>
            <div className="text-[11px] font-bold text-white font-mono truncate mt-0.5 tabular-nums">
              {formatBytes(snap.upSpeed)}/с
            </div>
          </div>
        </div>

        <div
          onClick={onOpenLogs}
          className="px-2.5 py-2 flex items-center gap-2 min-w-0 cursor-pointer rounded-r-xl hover:bg-white/[0.04] transition"
          title="Всего передано трафика по выбранному туннелю (нажмите для открытия журнала ядра)"
        >
          <Activity className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
          <div className="min-w-0">
            <div className="text-[8.5px] text-slate-400 uppercase tracking-wider leading-none">
              Трафик
            </div>
            <div className="text-[11px] font-bold text-emerald-300 font-mono truncate mt-0.5 tabular-nums">
              {formatBytes(totalBytes)}
            </div>
          </div>
        </div>
      </div>
    );
  }
);
