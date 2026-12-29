import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, Check, Compass, X } from "lucide-react";

export type TourTabId = "dashboard" | "premium" | "profiles" | "routing" | "vps" | "settings" | "about";

interface TourStep {
  id: string;
  tab: TourTabId;
  target: string;
  desktopOnly?: boolean;
  requiresDashboardProfiles?: boolean;
  titleRu: string;
  descRu: string;
  titleEn: string;
  descEn: string;
}

const TOUR_STEPS: TourStep[] = [
  {
    id: "connect",
    tab: "dashboard",
    target: "connect-btn",
    requiresDashboardProfiles: true,
    titleRu: "Подключение и переподключение",
    descRu:
      "Главная кнопка запускает и останавливает VPN. Справа — кнопка быстрого переподключения, а у нижней границы показан текущий режим сети (WinpkFilter, TUN или Proxy).",
    titleEn: "Connect & Reconnect",
    descEn:
      "The main button starts or stops the VPN tunnel. On the right is quick reconnect, and the bottom badge shows the active network mode (WinpkFilter, TUN, or Proxy).",
  },
  {
    id: "presets",
    tab: "dashboard",
    target: "presets-bar",
    requiresDashboardProfiles: true,
    titleRu: "Предустановки маршрутизации",
    descRu:
      "Переключайте готовые наборы правил (например, для браузера, работы или игр) в 1 клик прямо на лету — без разрыва текущего соединения.",
    titleEn: "Routing Presets",
    descEn:
      "Switch saved routing presets (e.g. browser, work, or gaming) in one click on the fly without dropping your active tunnel.",
  },
  {
    id: "keys",
    tab: "dashboard",
    target: "keys-list",
    requiresDashboardProfiles: true,
    titleRu: "Список ключей и профилей",
    descRu:
      "Здесь отображаются все добавленные ключи и подписки. Выберите нужный сервер, проверьте пинг или нажмите «Добавить», чтобы подключить новый ключ.",
    titleEn: "Keys & Profiles List",
    descEn:
      "All added keys and subscriptions live here. Pick a server, test ping, or click Add to import a new key.",
  },
  {
    id: "premium",
    tab: "premium",
    target: "premium-card",
    titleRu: "NeuroVeil Premium",
    descRu:
      "Готовые выделенные VPN-локации без самостоятельной настройки VPS. Активируйте ключ подписки (NV-PREM-...), добавляйте сразу несколько подписок — конфигурации и тарифы обновляются автоматически.",
    titleEn: "NeuroVeil Premium",
    descEn:
      "Ready-to-use dedicated VPN locations without setting up your own VPS. Activate a subscription key (NV-PREM-...), manage multiple subscriptions at once, and get automatic config updates.",
  },
  {
    id: "routing",
    tab: "routing",
    target: "split-toggle",
    titleRu: "Раздельное туннелирование",
    descRu:
      "Включите Split Tunneling и выберите режим: «Только выбранное через VPN» или «Весь трафик через VPN». В расширенном окне можно задавать приложения, домены и прямые исключения.",
    titleEn: "Split Tunneling",
    descEn:
      "Enable Split Tunneling and choose either Selected Apps via VPN or All Traffic via VPN. Use the extended modal to configure apps, domains, and direct exclusions.",
  },
  {
    id: "vps",
    tab: "vps",
    target: "vps-actions",
    titleRu: "Добавление ключей и VPS Автодеплой",
    descRu:
      "Вставляйте готовые ссылки/файлы с автоматической 3-шаговой проверкой работоспособности или разворачивайте собственный VPS-сервер в 1 клик.",
    titleEn: "Import Keys & VPS Auto-Deploy",
    descEn:
      "Paste keys or import config files with 3-step live validation, or deploy your own VPS server in one click.",
  },
  {
    id: "network_mode",
    tab: "settings",
    target: "network-mode",
    titleRu: "Режим работы сети",
    descRu:
      "На Windows доступны 3 режима: WinpkFilter (в VPN идут только выбранные программы, остальные работают напрямую в ядре), TUN (весь ПК) и лёгкий System Proxy. На Android используется встроенный системный VpnService с выбором приложений.",
    titleEn: "Network Operating Mode",
    descEn:
      "On Windows choose between WinpkFilter (only selected apps enter VPN while games stay native), TUN (system-wide), or lightweight System Proxy. On Android, the native VpnService tunnel handles per-app routing.",
  },
  {
    id: "sidebar_tools",
    tab: "dashboard",
    target: "sidebar-tools",
    desktopOnly: true,
    titleRu: "Меню, тест скорости и ядро sing-box",
    descRu:
      "Здесь можно развернуть боковую панель с подписями разделов, запустить встроенный тест скорости соединения и открыть журнал ядра sing-box.",
    titleEn: "Sidebar, Speedtest & sing-box Core",
    descEn:
      "Expand the sidebar to see section labels, run the built-in speed & latency test, or open the sing-box core log.",
  },
];

interface RectBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

interface OnboardingTourProps {
  open: boolean;
  language: "ru" | "en";
  isMobilePlatform: boolean;
  isLightTheme: boolean;
  hasDashboardProfiles?: boolean;
  onSelectTab: (tab: TourTabId) => void;
  onClose: (completed: boolean) => void;
}

export const OnboardingTour: React.FC<OnboardingTourProps> = ({
  open,
  language,
  isMobilePlatform,
  isLightTheme,
  hasDashboardProfiles = true,
  onSelectTab,
  onClose,
}) => {
  const steps = useMemo(
    () =>
      TOUR_STEPS.filter(
        (s) =>
          !(isMobilePlatform && s.desktopOnly) &&
          !(s.requiresDashboardProfiles && !hasDashboardProfiles)
      ),
    [isMobilePlatform, hasDashboardProfiles]
  );

  const [stepIndex, setStepIndex] = useState(0);
  const [targetRect, setTargetRect] = useState<RectBox | null>(null);
  const [arrowVisible, setArrowVisible] = useState(false);
  const [viewport, setViewport] = useState(() => ({
    w: typeof window !== "undefined" ? window.innerWidth : 460,
    h: typeof window !== "undefined" ? window.innerHeight : 748,
  }));
  const [cardHeight, setCardHeight] = useState(192);
  const cardRef = useRef<HTMLDivElement | null>(null);

  // Keep latest callbacks in refs so parent polling re-renders never re-trigger step measurement
  const onSelectTabRef = useRef(onSelectTab);
  onSelectTabRef.current = onSelectTab;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const safeIndex = Math.min(stepIndex, Math.max(0, steps.length - 1));
  const step = steps[safeIndex];

  useEffect(() => {
    if (steps.length > 0 && stepIndex >= steps.length) {
      setStepIndex(steps.length - 1);
    }
  }, [steps.length, stepIndex]);

  // Suppress tab-enter Y-slide animations while tour is active so coordinates never jump
  useEffect(() => {
    if (open) {
      document.body.dataset.tourActive = "true";
      setStepIndex(0);
      setArrowVisible(false);
    } else {
      delete document.body.dataset.tourActive;
      setTargetRect(null);
      setArrowVisible(false);
    }
    return () => {
      delete document.body.dataset.tourActive;
    };
  }, [open]);

  const measureTarget = useCallback((): boolean => {
    if (!open || !step) return false;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    setViewport((prev) => (prev.w === vw && prev.h === vh ? prev : { w: vw, h: vh }));

    const el = document.querySelector(`[data-tour="${step.target}"]`) as HTMLElement | null;
    if (!el) {
      return false;
    }

    try {
      el.scrollIntoView({ behavior: "instant" as ScrollBehavior, block: "nearest" });
    } catch {
      el.scrollIntoView({ block: "nearest" });
    }

    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) {
      return false;
    }

    const pad = 5;
    const left = Math.round(Math.max(4, r.left - pad));
    const top = Math.round(Math.max(4, r.top - pad));
    const right = Math.round(Math.min(vw - 4, r.right + pad));
    const bottom = Math.round(Math.min(vh - 4, r.bottom + pad));
    const next: RectBox = {
      left,
      top,
      width: Math.max(24, right - left),
      height: Math.max(24, bottom - top),
    };

    setTargetRect((prev) =>
      prev &&
      prev.left === next.left &&
      prev.top === next.top &&
      prev.width === next.width &&
      prev.height === next.height
        ? prev
        : next
    );
    return true;
  }, [open, step]);

  // Switch tab and retry measuring across frames until the target element is mounted & laid out
  useEffect(() => {
    if (!open || !step) return;
    onSelectTabRef.current(step.tab);
    setArrowVisible(false);
    setTargetRect(null);

    let cancelled = false;
    let rafId = 0;
    let arrowTimer = 0;
    const deadlineMs = performance.now() + 2000;

    const tryMeasure = () => {
      if (cancelled) return;
      const found = measureTarget();
      if (found) {
        arrowTimer = window.setTimeout(() => {
          if (!cancelled) setArrowVisible(true);
        }, 280);
      } else if (performance.now() < deadlineMs) {
        rafId = window.requestAnimationFrame(tryMeasure);
      } else {
        setTargetRect(null);
      }
    };

    rafId = window.requestAnimationFrame(() => {
      rafId = window.requestAnimationFrame(tryMeasure);
    });

    const onResize = () => {
      measureTarget();
    };
    window.addEventListener("resize", onResize);
    return () => {
      cancelled = true;
      window.cancelAnimationFrame(rafId);
      window.clearTimeout(arrowTimer);
      window.removeEventListener("resize", onResize);
    };
  }, [open, step?.id, measureTarget]);

  // Measure tooltip card height cleanly
  useLayoutEffect(() => {
    if (!open || !cardRef.current) return;
    const h = Math.round(cardRef.current.getBoundingClientRect().height);
    if (h > 40 && Math.abs(h - cardHeight) > 2) {
      setCardHeight(h);
    }
  }, [open, stepIndex, viewport.w, cardHeight]);

  // Keyboard navigation
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCloseRef.current(false);
      } else if (e.key === "ArrowRight" || e.key === "Enter") {
        e.preventDefault();
        if (safeIndex < steps.length - 1) {
          setStepIndex((i) => Math.min(steps.length - 1, i + 1));
        } else {
          onCloseRef.current(true);
        }
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setStepIndex((i) => Math.max(0, i - 1));
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, safeIndex, steps.length]);

  if (!open || !step) return null;

  const isEn = language === "en";
  const isFirst = safeIndex === 0;
  const isLast = safeIndex >= steps.length - 1;
  const title = isEn ? step.titleEn : step.titleRu;
  const desc = isEn ? step.descEn : step.descRu;

  // Compute tooltip position & arrow geometry
  const margin = 14;
  const cardWidth = Math.min(340, Math.max(250, viewport.w - margin * 2));
  const gap = 40;

  let cardLeft = Math.round((viewport.w - cardWidth) / 2);
  let cardTop = Math.round((viewport.h - cardHeight) / 2);
  let placement: "bottom" | "top" | "right" | "center" = "center";

  if (targetRect) {
    const isSidebarTarget =
      step.target === "sidebar-tools" && targetRect.left + targetRect.width < viewport.w * 0.45;

    if (isSidebarTarget) {
      placement = "right";
      cardLeft = Math.min(
        viewport.w - cardWidth - margin,
        Math.round(targetRect.left + targetRect.width + 38)
      );
      cardTop = Math.max(
        margin,
        Math.min(
          viewport.h - cardHeight - margin,
          Math.round(targetRect.top + targetRect.height / 2 - cardHeight / 2 - 20)
        )
      );
    } else {
      const spaceBelow = viewport.h - (targetRect.top + targetRect.height) - margin;
      const spaceAbove = targetRect.top - margin;

      if (spaceBelow >= cardHeight + gap || spaceBelow >= spaceAbove) {
        placement = "bottom";
        cardTop = Math.min(
          viewport.h - cardHeight - margin,
          Math.round(targetRect.top + targetRect.height + gap)
        );
      } else {
        placement = "top";
        cardTop = Math.max(margin, Math.round(targetRect.top - cardHeight - gap));
      }

      const desiredLeft = targetRect.left + targetRect.width / 2 - cardWidth / 2;
      cardLeft = Math.max(margin, Math.min(viewport.w - cardWidth - margin, Math.round(desiredLeft)));
    }
  }

  // Compute curved SVG arrow from tooltip card edge to spotlight edge
  let arrowPath = "";
  let arrowTip: { x: number; y: number; angleDeg: number } | null = null;
  if (targetRect && placement !== "center") {
    const tCx = targetRect.left + targetRect.width / 2;
    const tCy = targetRect.top + targetRect.height / 2;
    const cCx = cardLeft + cardWidth / 2;
    const cCy = cardTop + cardHeight / 2;

    let sx = cCx;
    let sy = cardTop;
    let ex = tCx;
    let ey = targetRect.top + targetRect.height;
    let cx = (sx + ex) / 2;
    let cy = (sy + ey) / 2;

    if (placement === "bottom") {
      sx = Math.max(cardLeft + 28, Math.min(cardLeft + cardWidth - 28, tCx + 18));
      sy = cardTop - 2;
      ex = Math.max(targetRect.left + 20, Math.min(targetRect.left + targetRect.width - 20, tCx));
      ey = targetRect.top + targetRect.height + 5;
      cx = (sx + ex) / 2 + (sx > ex ? 14 : -14);
      cy = (sy + ey) / 2;
    } else if (placement === "top") {
      sx = Math.max(cardLeft + 28, Math.min(cardLeft + cardWidth - 28, tCx + 18));
      sy = cardTop + cardHeight + 2;
      ex = Math.max(targetRect.left + 20, Math.min(targetRect.left + targetRect.width - 20, tCx));
      ey = targetRect.top - 5;
      cx = (sx + ex) / 2 + (sx > ex ? 14 : -14);
      cy = (sy + ey) / 2;
    } else if (placement === "right") {
      sx = cardLeft - 2;
      sy = Math.max(cardTop + 28, Math.min(cardTop + cardHeight - 28, cCy));
      ex = targetRect.left + targetRect.width + 6;
      ey = tCy;
      cx = (sx + ex) / 2;
      cy = (sy + ey) / 2 - 14;
    }

    const dist = Math.hypot(ex - sx, ey - sy);
    if (dist > 14) {
      arrowPath = `M ${sx} ${sy} Q ${cx} ${cy} ${ex} ${ey}`;
      const angleDeg = (Math.atan2(ey - cy, ex - cx) * 180) / Math.PI;
      arrowTip = { x: ex, y: ey, angleDeg };
    }
  }

  return (
    <div
      className="fixed inset-0 z-[210] select-none overflow-hidden"
      role="dialog"
      aria-modal="true"
      aria-label={isEn ? "Interactive Guide" : "Обучение NeuroVeil VPN"}
    >
      {/* Click blocker over the app while tour is running */}
      <div className="fixed inset-0 z-[210]" />

      {/* Single Rounded Spotlight Cutout (box-shadow 9999px creates perfectly rounded 16px backdrop) */}
      {targetRect ? (
        <div
          className="app-tour-spotlight fixed z-[211] pointer-events-none"
          style={{
            left: targetRect.left,
            top: targetRect.top,
            width: targetRect.width,
            height: targetRect.height,
          }}
        />
      ) : (
        <div className="app-tour-fallback-dim fixed inset-0 z-[211] pointer-events-none" />
      )}

      {/* Smoothly fading Animated Curved Directional Arrow pointing from Tooltip to Target */}
      {arrowPath && arrowTip && (() => {
        const arrowColor = isLightTheme ? "#0284c7" : "#f4f4f5";
        return (
          <svg
            className="fixed inset-0 w-full h-full pointer-events-none z-[212] transition-opacity duration-200"
            style={{ opacity: arrowVisible ? 1 : 0 }}
            viewBox={`0 0 ${viewport.w} ${viewport.h}`}
          >
            <defs>
              <filter id="nv-tour-arrow-glow" x="-40%" y="-40%" width="180%" height="180%">
                <feGaussianBlur stdDeviation="2.2" result="blur" />
                <feMerge>
                  <feMergeNode in="blur" />
                  <feMergeNode in="SourceGraphic" />
                </feMerge>
              </filter>
            </defs>
            <path
              d={arrowPath}
              fill="none"
              stroke={arrowColor}
              strokeWidth="2.4"
              strokeLinecap="round"
              strokeDasharray="6 5"
              filter="url(#nv-tour-arrow-glow)"
              className="nv-tour-arrow-path"
            />
            <g
              transform={`translate(${arrowTip.x}, ${arrowTip.y}) rotate(${arrowTip.angleDeg})`}
              filter="url(#nv-tour-arrow-glow)"
            >
              <polygon points="0,0 -11,-5.5 -8.5,0 -11,5.5" fill={arrowColor} />
            </g>
          </svg>
        );
      })()}

      {/* Floating Guide Tooltip Card — ALWAYS visible and styled to match active theme */}
      <div
        ref={cardRef}
        className="app-tour-card fixed left-0 top-0 z-[215] rounded-2xl border p-4 shadow-2xl min-h-[186px] flex flex-col justify-between gap-3"
        style={{
          width: cardWidth,
          transform: `translate3d(${cardLeft}px, ${cardTop}px, 0)`,
        }}
      >
        <div className="space-y-2.5">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-2 min-w-0">
              <div
                className={`w-7 h-7 rounded-xl border flex items-center justify-center shrink-0 ${
                  isLightTheme
                    ? "bg-sky-500/12 border-sky-500/30"
                    : "bg-white/10 border-white/20"
                }`}
              >
                <Compass
                  className={`w-4 h-4 ${isLightTheme ? "text-sky-600" : "text-zinc-100"}`}
                />
              </div>
              <div className="min-w-0">
                <div
                  className={`text-[10px] font-mono font-bold uppercase tracking-wider ${
                    isLightTheme ? "text-sky-600" : "text-zinc-400"
                  }`}
                >
                  {isEn
                    ? `Guide • Step ${safeIndex + 1} of ${steps.length}`
                    : `Обучение • Шаг ${safeIndex + 1} из ${steps.length}`}
                </div>
                <h3
                  className={`text-[13.5px] font-bold leading-snug ${
                    isLightTheme ? "text-slate-900" : "text-white"
                  }`}
                >
                  {title}
                </h3>
              </div>
            </div>

            <button
              type="button"
              onClick={() => onCloseRef.current(false)}
              className={`w-7 h-7 rounded-lg flex items-center justify-center transition cursor-pointer shrink-0 ${
                isLightTheme
                  ? "text-slate-500 hover:text-slate-900 hover:bg-slate-200/80"
                  : "text-zinc-400 hover:text-white hover:bg-white/10"
              }`}
              title={isEn ? "Close guide" : "Закрыть обучение"}
            >
              <X className="w-4 h-4" />
            </button>
          </div>

          <p
            className={`text-[11.5px] leading-relaxed ${
              isLightTheme ? "text-slate-600" : "text-zinc-300"
            }`}
          >
            {desc}
          </p>
        </div>

        {/* Step dots + Prev/Next controls */}
        <div className="flex items-center justify-between gap-2 pt-1">
          <div className="flex items-center gap-1.5">
            {steps.map((s, idx) => (
              <button
                key={s.id}
                type="button"
                onClick={() => setStepIndex(idx)}
                aria-label={`${idx + 1}`}
                className={`h-1.5 rounded-full transition-all cursor-pointer ${
                  idx === safeIndex
                    ? isLightTheme
                      ? "w-5 bg-sky-600 shadow-[0_0_8px_rgba(2,132,199,0.5)]"
                      : "w-5 bg-white shadow-[0_0_8px_rgba(255,255,255,0.6)]"
                    : idx < safeIndex
                    ? isLightTheme
                      ? "w-1.5 bg-sky-400/70"
                      : "w-1.5 bg-white/55"
                    : isLightTheme
                    ? "w-1.5 bg-slate-300 hover:bg-slate-400"
                    : "w-1.5 bg-white/20 hover:bg-white/40"
                }`}
              />
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            {!isFirst && (
              <button
                type="button"
                onClick={() => setStepIndex((i) => Math.max(0, i - 1))}
                className={`h-8 px-2.5 rounded-xl text-[11px] font-semibold flex items-center gap-1 transition cursor-pointer ${
                  isLightTheme
                    ? "bg-slate-200/80 hover:bg-slate-300/80 text-slate-700"
                    : "bg-white/10 hover:bg-white/15 text-zinc-200"
                }`}
              >
                <ArrowLeft className="w-3.5 h-3.5" />
                <span>{isEn ? "Back" : "Назад"}</span>
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                if (isLast) {
                  onCloseRef.current(true);
                } else {
                  setStepIndex((i) => Math.min(steps.length - 1, i + 1));
                }
              }}
              className={`h-8 px-3.5 rounded-xl font-bold text-[11px] flex items-center gap-1 transition cursor-pointer ${
                isLightTheme
                  ? "bg-gradient-to-r from-sky-600 to-blue-600 hover:from-sky-500 hover:to-blue-500 text-white shadow-md shadow-sky-600/25 keep-white"
                  : "bg-gradient-to-r from-zinc-100 to-zinc-300 hover:from-white hover:to-zinc-200 text-zinc-950 shadow-md shadow-white/15"
              }`}
            >
              {isLast ? (
                <>
                  <Check className="w-3.5 h-3.5" />
                  <span>{isEn ? "Finish" : "Готово"}</span>
                </>
              ) : (
                <>
                  <span>{isEn ? "Next" : "Далее"}</span>
                  <ArrowRight className="w-3.5 h-3.5" />
                </>
              )}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
