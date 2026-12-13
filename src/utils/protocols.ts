import type React from "react";
import { isHydraProtocol } from "./formatters";

export interface ProtocolMeta {
  id: string;
  label: string;
  shortBadge: string;
  description: string;
  accent: string;
  accentTo?: string;
  bg: string;
  border: string;
  text: string;
  gradient?: string;
  gradientLine?: string;
  isHybrid?: boolean;
}

export const PROTOCOL_CATALOG: Record<string, ProtocolMeta> = {
  veil: {
    id: "veil",
    label: "Veil Hybrid",
    shortBadge: "QUIC/H3 • Авто-H2",
    description:
      "Фирменный скоростной гибрид NeuroVeil: QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) с авто-фоллбэком в TLS 1.3 HTTP/2, Anti-TLS-in-TLS паддингом и HTTPS-фасадом.",
    accent: "#10b981",
    accentTo: "#06b6d4",
    bg: "rgba(16, 185, 129, 0.16)",
    border: "rgba(52, 211, 153, 0.62)",
    text: "#6ee7b7",
    gradient:
      "linear-gradient(135deg, rgba(16, 185, 129, 0.30), rgba(6, 182, 212, 0.28), rgba(59, 130, 246, 0.30))",
    gradientLine: "linear-gradient(180deg, #34d399 0%, #06b6d4 52%, #3b82f6 100%)",
    isHybrid: true,
  },
  obscure: {
    id: "obscure",
    label: "Obscure Stealth",
    shortBadge: "TLS 1.3 • H2/Split",
    description:
      "Анти-DPI стелс-протокол против 16 КБ отсечки и блокировки UDP: TLS 1.3 HTTP/2 или Split-HTTP (<10 КБ POST + GET), умный паддинг, CDN/Relay и HTTPS-фасад.",
    accent: "#a855f7",
    accentTo: "#ec4899",
    bg: "rgba(168, 85, 247, 0.16)",
    border: "rgba(192, 132, 252, 0.62)",
    text: "#e9d5ff",
    gradient:
      "linear-gradient(135deg, rgba(139, 92, 246, 0.30), rgba(168, 85, 247, 0.28), rgba(236, 72, 153, 0.30))",
    gradientLine: "linear-gradient(180deg, #8b5cf6 0%, #c084fc 52%, #ec4899 100%)",
    isHybrid: true,
  },
  enigma_v2: {
    id: "enigma_v2",
    label: "Enigma v2 Hydra",
    shortBadge: "TLS 1.3 • Анти-16КБ",
    description:
      "Анти-DPI протокол против отсечки 16 КБ и блокировки IP VPS: пул коротких TLS 1.3 + HTTP/1.1 микро-потоков (<13 КБ/сокет), 16КБ книга .nvkey и опциональный CDN/Relay.",
    accent: "#22d3ee",
    accentTo: "#818cf8",
    bg: "rgba(14, 165, 233, 0.16)",
    border: "rgba(56, 189, 248, 0.62)",
    text: "#a5f3fc",
    gradient:
      "linear-gradient(135deg, rgba(6, 182, 212, 0.30), rgba(59, 130, 246, 0.28), rgba(129, 140, 248, 0.32))",
    gradientLine: "linear-gradient(180deg, #22d3ee 0%, #3b82f6 52%, #818cf8 100%)",
    isHybrid: true,
  },
  vless: {
    id: "vless",
    label: "VLESS Reality",
    shortBadge: "TCP 443 • TLS 1.3",
    description:
      "Маскировка под легитимный TLS 1.3 (Chrome uTLS) на TCP 443 без домена. Оптимален против DPI.",
    accent: "#22d3ee",
    bg: "rgba(6, 182, 212, 0.14)",
    border: "rgba(34, 211, 238, 0.45)",
    text: "#67e8f9",
  },
  enigma: {
    id: "enigma",
    label: "Enigma v1 (Прототип)",
    shortBadge: "UDP • Ротор .nvkey",
    description:
      "Полиморфный анти-DPI туннель: каждое рукопожатие уникально по 16КБ ключ-книге (.nvkey), ротация 3 роторов, мимикрия QUIC/STUN/DTLS/DNS и 1-RTT WireGuard внутри.",
    accent: "#f59e0b",
    accentTo: "#fb7185",
    bg: "rgba(245, 158, 11, 0.16)",
    border: "rgba(251, 191, 36, 0.58)",
    text: "#fde68a",
    gradient:
      "linear-gradient(135deg, rgba(245, 158, 11, 0.28), rgba(249, 115, 22, 0.26), rgba(244, 63, 94, 0.28))",
    gradientLine: "linear-gradient(180deg, #fbbf24 0%, #f97316 50%, #fb7185 100%)",
    isHybrid: true,
  },
  amneziawg: {
    id: "amneziawg",
    label: "Amnezia 3.1",
    shortBadge: "UDP • HPK + H1–H4",
    description:
      "Модифицированный WireGuard с шифрованием заголовков (HPK), случайными H1–H4 и мусорными пакетами Jc.",
    accent: "#34d399",
    bg: "rgba(16, 185, 129, 0.14)",
    border: "rgba(52, 211, 153, 0.45)",
    text: "#6ee7b7",
  },
  awg_quic: {
    id: "awg_quic",
    label: "AWG + QUIC Pre-Warm",
    shortBadge: "ГИБРИД • UDP + QUIC",
    description:
      "Гибридный прогрев UDP: за 15 мс до старта AmneziaWG шлёт STUN и QUIC v1 Initial для пробития stateful-фаерволов.",
    accent: "#38bdf8",
    accentTo: "#34d399",
    bg: "rgba(14, 165, 233, 0.16)",
    border: "rgba(45, 212, 191, 0.58)",
    text: "#7dd3fc",
    gradient: "linear-gradient(135deg, rgba(14, 165, 233, 0.30), rgba(16, 185, 129, 0.30))",
    gradientLine: "linear-gradient(180deg, #38bdf8 0%, #2dd4bf 50%, #34d399 100%)",
    isHybrid: true,
  },
  awg_vless: {
    id: "awg_vless",
    label: "Гибрид AWG + Reality",
    shortBadge: "ГИБРИД • AWG + TCP 443",
    description:
      "Двухслойная капсула: трафик AmneziaWG инкапсулируется в TLS 1.3 VLESS Reality (TCP 443) при блокировке UDP.",
    accent: "#34d399",
    accentTo: "#e879f9",
    bg: "rgba(217, 70, 239, 0.16)",
    border: "rgba(232, 121, 249, 0.58)",
    text: "#f0abfc",
    gradient:
      "linear-gradient(135deg, rgba(16, 185, 129, 0.28), rgba(6, 182, 212, 0.24), rgba(217, 70, 239, 0.34))",
    gradientLine: "linear-gradient(180deg, #34d399 0%, #22d3ee 50%, #e879f9 100%)",
    isHybrid: true,
  },
  awg2: {
    id: "awg2",
    label: "AmneziaWG 2.0",
    shortBadge: "UDP • Классик AWG",
    description:
      "Облегчённая совместимая версия AmneziaWG 2.0 без HPK для клиентов AmneziaVPN старых и мобильных версий.",
    accent: "#2dd4bf",
    bg: "rgba(20, 184, 166, 0.14)",
    border: "rgba(45, 212, 191, 0.45)",
    text: "#5eead4",
  },
  hysteria2: {
    id: "hysteria2",
    label: "Hysteria 2",
    shortBadge: "UDP QUIC • BBR",
    description:
      "Скоростной UDP QUIC с обфускацией Salamander и прыжками по портам (Port Hopping) для нестабильных сетей.",
    accent: "#c084fc",
    bg: "rgba(168, 85, 247, 0.14)",
    border: "rgba(192, 132, 252, 0.45)",
    text: "#d8b4fe",
  },
  tuic: {
    id: "tuic",
    label: "TUIC v5",
    shortBadge: "UDP QUIC • 0-RTT",
    description:
      "Лёгкий UDP QUIC-протокол с 0-RTT рукопожатием и BBR — минимальный пинг для игр и потокового видео.",
    accent: "#818cf8",
    bg: "rgba(99, 102, 241, 0.14)",
    border: "rgba(129, 140, 248, 0.45)",
    text: "#a5b4fc",
  },
  shadowtls: {
    id: "shadowtls",
    label: "ShadowTLS v3",
    shortBadge: "TCP 8443 • TLS 1.3",
    description:
      "Верификация рукопожатия L7 TLS 1.3 с защитой от активного зондирования поверх доверенных SNI-доменов.",
    accent: "#f472b6",
    bg: "rgba(236, 72, 153, 0.14)",
    border: "rgba(244, 114, 182, 0.45)",
    text: "#f9a8d4",
  },
  shadowsocks: {
    id: "shadowsocks",
    label: "Shadowsocks 2022",
    shortBadge: "TCP/UDP • AEAD",
    description:
      "Современный стандарт шифрования 2022-blake3-aes-gcm с минимальной нагрузкой на CPU и высокой скоростью.",
    accent: "#fbbf24",
    bg: "rgba(245, 158, 11, 0.14)",
    border: "rgba(251, 191, 36, 0.45)",
    text: "#fcd34d",
  },
  vless_ws: {
    id: "vless_ws",
    label: "Cloudflare CDN WS",
    shortBadge: "WS • CDN Shield",
    description:
      "VLESS поверх WebSocket для проксирования трафика через сеть Cloudflare CDN и обхода блокировок по IP.",
    accent: "#fb923c",
    bg: "rgba(249, 115, 22, 0.14)",
    border: "rgba(251, 146, 60, 0.45)",
    text: "#fdba74",
  },
  webrtc: {
    id: "webrtc",
    label: "WebRTC Steganography",
    shortBadge: "gRPC • Media",
    description:
      "Стеганография трафика через HTTP/2 gRPC с имитацией медиапотоков звонков (WebRTC) в реальном времени.",
    accent: "#a3e635",
    bg: "rgba(132, 204, 22, 0.14)",
    border: "rgba(163, 230, 53, 0.45)",
    text: "#bef264",
  },
  ssh: {
    id: "ssh",
    label: "SSH Tunnel",
    shortBadge: "TCP 22 • Direct",
    description:
      "Прямой зашифрованный SSH-туннель (TCP 22) с SOCKS5/портовым форвардингом без установки сторонних ядер.",
    accent: "#a78bfa",
    bg: "rgba(139, 92, 246, 0.14)",
    border: "rgba(167, 139, 250, 0.45)",
    text: "#c4b5fd",
  },
  wireguard: {
    id: "wireguard",
    label: "WireGuard",
    shortBadge: "UDP • Классик",
    description:
      "Классический высокопроизводительный туннель ядра на базе Curve25519 и ChaCha20Poly1305.",
    accent: "#fb7185",
    bg: "rgba(244, 63, 94, 0.14)",
    border: "rgba(251, 113, 133, 0.45)",
    text: "#fda4af",
  },
};

export function getProtocolMeta(protocol: string, version?: string | null): ProtocolMeta {
  const p = (protocol || "").toLowerCase();
  if (p === "wg") return PROTOCOL_CATALOG.wireguard;
  if (p === "veil" || p === "veil_hybrid") return PROTOCOL_CATALOG.veil;
  if (p === "obscure" || p === "obscure_stealth") return PROTOCOL_CATALOG.obscure;
  if (p === "hydra" || p === "enigma2" || p === "enigma_v2") return PROTOCOL_CATALOG.enigma_v2;
  if (p === "awg2" || (p === "amneziawg" && version === "2.0")) return PROTOCOL_CATALOG.awg2;
  if (PROTOCOL_CATALOG[p]) return PROTOCOL_CATALOG[p];
  return {
    id: p || "proxy",
    label: protocol ? protocol.toUpperCase() : "PROXY",
    shortBadge: "PROXY",
    description: "Стандартный прокси-протокол.",
    accent: "#94a3b8",
    bg: "rgba(100, 116, 139, 0.16)",
    border: "rgba(148, 163, 184, 0.4)",
    text: "#cbd5e1",
  };
}

export const LIGHT_PROTOCOL_COLORS: Record<
  string,
  { text: string; border: string; bg: string; gradient?: string }
> = {
  veil: {
    text: "#047857",
    border: "rgba(5, 150, 105, 0.48)",
    bg: "rgba(16, 185, 129, 0.16)",
    gradient:
      "linear-gradient(135deg, rgba(16, 185, 129, 0.22), rgba(6, 182, 212, 0.20), rgba(59, 130, 246, 0.20))",
  },
  obscure: {
    text: "#7e22ce",
    border: "rgba(147, 51, 234, 0.48)",
    bg: "rgba(168, 85, 247, 0.16)",
    gradient:
      "linear-gradient(135deg, rgba(139, 92, 246, 0.22), rgba(168, 85, 247, 0.20), rgba(236, 72, 153, 0.20))",
  },
  enigma_v2: {
    text: "#0369a1",
    border: "rgba(2, 132, 199, 0.48)",
    bg: "rgba(14, 165, 233, 0.16)",
    gradient:
      "linear-gradient(135deg, rgba(6, 182, 212, 0.22), rgba(59, 130, 246, 0.20), rgba(99, 102, 241, 0.22))",
  },
  vless: { text: "#0e7490", border: "rgba(14, 116, 144, 0.38)", bg: "rgba(6, 182, 212, 0.14)" },
  enigma: {
    text: "#b45309",
    border: "rgba(217, 119, 6, 0.45)",
    bg: "rgba(245, 158, 11, 0.15)",
    gradient:
      "linear-gradient(135deg, rgba(245, 158, 11, 0.20), rgba(249, 115, 22, 0.18), rgba(244, 63, 94, 0.20))",
  },
  amneziawg: { text: "#047857", border: "rgba(4, 120, 87, 0.38)", bg: "rgba(16, 185, 129, 0.14)" },
  awg_quic: {
    text: "#0369a1",
    border: "rgba(13, 148, 136, 0.45)",
    bg: "rgba(14, 165, 233, 0.15)",
    gradient: "linear-gradient(135deg, rgba(14, 165, 233, 0.20), rgba(16, 185, 129, 0.22))",
  },
  awg_vless: {
    text: "#a21caf",
    border: "rgba(162, 28, 175, 0.42)",
    bg: "rgba(217, 70, 239, 0.14)",
    gradient:
      "linear-gradient(135deg, rgba(16, 185, 129, 0.18), rgba(6, 182, 212, 0.16), rgba(217, 70, 239, 0.22))",
  },
  awg2: { text: "#0f766e", border: "rgba(15, 118, 110, 0.38)", bg: "rgba(20, 184, 166, 0.14)" },
  hysteria2: { text: "#7e22ce", border: "rgba(126, 34, 206, 0.38)", bg: "rgba(168, 85, 247, 0.14)" },
  tuic: { text: "#4338ca", border: "rgba(67, 56, 202, 0.38)", bg: "rgba(99, 102, 241, 0.14)" },
  shadowtls: { text: "#be185d", border: "rgba(190, 24, 93, 0.38)", bg: "rgba(236, 72, 153, 0.14)" },
  shadowsocks: { text: "#b45309", border: "rgba(180, 83, 9, 0.38)", bg: "rgba(245, 158, 11, 0.15)" },
  vless_ws: { text: "#c2410c", border: "rgba(194, 65, 12, 0.38)", bg: "rgba(249, 115, 22, 0.14)" },
  webrtc: { text: "#3f6212", border: "rgba(63, 98, 18, 0.38)", bg: "rgba(132, 204, 22, 0.16)" },
  ssh: { text: "#6d28d9", border: "rgba(109, 40, 217, 0.38)", bg: "rgba(139, 92, 246, 0.14)" },
  wireguard: { text: "#be123c", border: "rgba(190, 18, 60, 0.38)", bg: "rgba(244, 63, 94, 0.14)" },
};

export function getProtocolBadgeStyle(
  meta: ProtocolMeta,
  lightTheme: boolean
): React.CSSProperties {
  if (!lightTheme) {
    return {
      background: meta.isHybrid ? meta.gradient : meta.bg,
      borderColor: meta.border,
      color: meta.text,
    };
  }
  const light = LIGHT_PROTOCOL_COLORS[meta.id];
  if (!light) {
    return {
      background: "rgba(100, 116, 139, 0.14)",
      borderColor: "rgba(71, 85, 105, 0.35)",
      color: "#334155",
    };
  }
  return {
    background: meta.isHybrid ? light.gradient || light.bg : light.bg,
    borderColor: light.border,
    color: light.text,
  };
}

export interface ProtocolPowerTheme {
  idleBg: string;
  idleBorder: string;
  idleGlow: string;
  idleIconBg: string;
  connectedBg: string;
  connectedBorder: string;
  connectedGlow: string;
  connectedIconBg: string;
  pulseOverlay: string;
  dotColor: string;
}

export const PROTOCOL_POWER_THEMES: Record<string, ProtocolPowerTheme> = {
  veil: {
    idleBg: "linear-gradient(135deg, #041f1c 0%, #063d3f 52%, #0c2b4e 100%)",
    idleBorder: "rgba(52, 211, 153, 0.65)",
    idleGlow: "0 4px 18px -4px rgba(16, 185, 129, 0.38)",
    idleIconBg: "linear-gradient(135deg, rgba(16, 185, 129, 0.38), rgba(6, 182, 212, 0.38))",
    connectedBg: "linear-gradient(135deg, #047857 0%, #0891b2 52%, #1d4ed8 100%)",
    connectedBorder: "rgba(110, 231, 183, 0.72)",
    connectedGlow: "0 6px 22px -4px rgba(16, 185, 129, 0.52)",
    connectedIconBg: "linear-gradient(135deg, #10b981, #06b6d4)",
    pulseOverlay: "rgba(52, 211, 153, 0.16)",
    dotColor: "#6ee7b7",
  },
  obscure: {
    idleBg: "linear-gradient(135deg, #1b0c2e 0%, #3b1354 52%, #4c113a 100%)",
    idleBorder: "rgba(192, 132, 252, 0.65)",
    idleGlow: "0 4px 18px -4px rgba(168, 85, 247, 0.38)",
    idleIconBg: "linear-gradient(135deg, rgba(139, 92, 246, 0.38), rgba(236, 72, 153, 0.38))",
    connectedBg: "linear-gradient(135deg, #6d28d9 0%, #9333ea 52%, #db2777 100%)",
    connectedBorder: "rgba(233, 213, 255, 0.72)",
    connectedGlow: "0 6px 22px -4px rgba(168, 85, 247, 0.52)",
    connectedIconBg: "linear-gradient(135deg, #8b5cf6, #ec4899)",
    pulseOverlay: "rgba(192, 132, 252, 0.16)",
    dotColor: "#e9d5ff",
  },
  enigma_v2: {
    idleBg: "linear-gradient(135deg, #071b2e 0%, #0e3a5c 52%, #1e1b4b 100%)",
    idleBorder: "rgba(56, 189, 248, 0.65)",
    idleGlow: "0 4px 18px -4px rgba(56, 189, 248, 0.38)",
    idleIconBg: "linear-gradient(135deg, rgba(6, 182, 212, 0.38), rgba(99, 102, 241, 0.38))",
    connectedBg: "linear-gradient(135deg, #0369a1 0%, #2563eb 52%, #4f46e5 100%)",
    connectedBorder: "rgba(165, 243, 252, 0.72)",
    connectedGlow: "0 6px 22px -4px rgba(56, 189, 248, 0.52)",
    connectedIconBg: "linear-gradient(135deg, #06b6d4, #6366f1)",
    pulseOverlay: "rgba(56, 189, 248, 0.16)",
    dotColor: "#a5f3fc",
  },
  vless: {
    idleBg: "linear-gradient(135deg, #0b1628 0%, #0e3a4d 100%)",
    idleBorder: "rgba(34, 211, 238, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(34, 211, 238, 0.30)",
    idleIconBg: "rgba(6, 182, 212, 0.28)",
    connectedBg: "linear-gradient(135deg, #0e7490 0%, #0891b2 50%, #0e7490 100%)",
    connectedBorder: "rgba(103, 232, 249, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(34, 211, 238, 0.45)",
    connectedIconBg: "#06b6d4",
    pulseOverlay: "rgba(34, 211, 238, 0.14)",
    dotColor: "#67e8f9",
  },
  enigma: {
    idleBg: "linear-gradient(135deg, #24130a 0%, #5c240c 52%, #68132b 100%)",
    idleBorder: "rgba(251, 191, 36, 0.62)",
    idleGlow: "0 4px 16px -4px rgba(245, 158, 11, 0.34)",
    idleIconBg: "linear-gradient(135deg, rgba(245, 158, 11, 0.36), rgba(244, 63, 94, 0.36))",
    connectedBg: "linear-gradient(135deg, #b45309 0%, #ea580c 52%, #be123c 100%)",
    connectedBorder: "rgba(253, 230, 138, 0.70)",
    connectedGlow: "0 6px 20px -4px rgba(245, 158, 11, 0.48)",
    connectedIconBg: "linear-gradient(135deg, #f59e0b, #f43f5e)",
    pulseOverlay: "rgba(251, 191, 36, 0.15)",
    dotColor: "#fde68a",
  },
  amneziawg: {
    idleBg: "linear-gradient(135deg, #0b1918 0%, #0b4432 100%)",
    idleBorder: "rgba(52, 211, 153, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(52, 211, 153, 0.30)",
    idleIconBg: "rgba(16, 185, 129, 0.28)",
    connectedBg: "linear-gradient(135deg, #047857 0%, #059669 50%, #0d9488 100%)",
    connectedBorder: "rgba(110, 231, 183, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(16, 185, 129, 0.45)",
    connectedIconBg: "#10b981",
    pulseOverlay: "rgba(52, 211, 153, 0.14)",
    dotColor: "#6ee7b7",
  },
  awg_quic: {
    idleBg: "linear-gradient(135deg, #0b1829 0%, #0c4a6e 52%, #065f46 100%)",
    idleBorder: "rgba(45, 212, 191, 0.62)",
    idleGlow: "0 4px 16px -4px rgba(56, 189, 248, 0.32)",
    idleIconBg: "linear-gradient(135deg, rgba(14, 165, 233, 0.36), rgba(16, 185, 129, 0.36))",
    connectedBg: "linear-gradient(135deg, #0369a1 0%, #0d9488 52%, #059669 100%)",
    connectedBorder: "rgba(94, 234, 212, 0.68)",
    connectedGlow: "0 6px 20px -4px rgba(45, 212, 191, 0.45)",
    connectedIconBg: "linear-gradient(135deg, #0ea5e9, #10b981)",
    pulseOverlay: "rgba(45, 212, 191, 0.15)",
    dotColor: "#5eead4",
  },
  awg_vless: {
    idleBg: "linear-gradient(135deg, #064e3b 0%, #164e63 50%, #701a75 100%)",
    idleBorder: "rgba(232, 121, 249, 0.62)",
    idleGlow: "0 4px 16px -4px rgba(232, 121, 249, 0.32)",
    idleIconBg: "linear-gradient(135deg, rgba(16, 185, 129, 0.34), rgba(217, 70, 239, 0.42))",
    connectedBg: "linear-gradient(135deg, #059669 0%, #0891b2 48%, #a21caf 100%)",
    connectedBorder: "rgba(240, 171, 252, 0.68)",
    connectedGlow: "0 6px 20px -4px rgba(232, 121, 249, 0.48)",
    connectedIconBg: "linear-gradient(135deg, #10b981, #d946ef)",
    pulseOverlay: "rgba(232, 121, 249, 0.14)",
    dotColor: "#f0abfc",
  },
  awg2: {
    idleBg: "linear-gradient(135deg, #0a1b1b 0%, #115e59 100%)",
    idleBorder: "rgba(45, 212, 191, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(45, 212, 191, 0.30)",
    idleIconBg: "rgba(20, 184, 166, 0.28)",
    connectedBg: "linear-gradient(135deg, #0f766e 0%, #0d9488 50%, #0f766e 100%)",
    connectedBorder: "rgba(94, 234, 212, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(20, 184, 166, 0.45)",
    connectedIconBg: "#14b8a6",
    pulseOverlay: "rgba(45, 212, 191, 0.14)",
    dotColor: "#5eead4",
  },
  hysteria2: {
    idleBg: "linear-gradient(135deg, #18102a 0%, #4c1d95 100%)",
    idleBorder: "rgba(192, 132, 252, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(192, 132, 252, 0.30)",
    idleIconBg: "rgba(168, 85, 247, 0.30)",
    connectedBg: "linear-gradient(135deg, #6b21a8 0%, #9333ea 50%, #7e22ce 100%)",
    connectedBorder: "rgba(216, 180, 254, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(168, 85, 247, 0.45)",
    connectedIconBg: "#a855f7",
    pulseOverlay: "rgba(192, 132, 252, 0.14)",
    dotColor: "#d8b4fe",
  },
  tuic: {
    idleBg: "linear-gradient(135deg, #11152c 0%, #312e81 100%)",
    idleBorder: "rgba(129, 140, 248, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(129, 140, 248, 0.30)",
    idleIconBg: "rgba(99, 102, 241, 0.30)",
    connectedBg: "linear-gradient(135deg, #3730a3 0%, #4f46e5 50%, #4338ca 100%)",
    connectedBorder: "rgba(165, 180, 252, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(99, 102, 241, 0.45)",
    connectedIconBg: "#6366f1",
    pulseOverlay: "rgba(129, 140, 248, 0.14)",
    dotColor: "#a5b4fc",
  },
  shadowtls: {
    idleBg: "linear-gradient(135deg, #24101e 0%, #831843 100%)",
    idleBorder: "rgba(244, 114, 182, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(244, 114, 182, 0.30)",
    idleIconBg: "rgba(236, 72, 153, 0.30)",
    connectedBg: "linear-gradient(135deg, #9d174d 0%, #db2777 50%, #be185d 100%)",
    connectedBorder: "rgba(249, 168, 212, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(236, 72, 153, 0.45)",
    connectedIconBg: "#ec4899",
    pulseOverlay: "rgba(244, 114, 182, 0.14)",
    dotColor: "#f9a8d4",
  },
  shadowsocks: {
    idleBg: "linear-gradient(135deg, #21170a 0%, #78350f 100%)",
    idleBorder: "rgba(251, 191, 36, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(251, 191, 36, 0.28)",
    idleIconBg: "rgba(245, 158, 11, 0.28)",
    connectedBg: "linear-gradient(135deg, #92400e 0%, #d97706 50%, #b45309 100%)",
    connectedBorder: "rgba(252, 211, 77, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(245, 158, 11, 0.45)",
    connectedIconBg: "#f59e0b",
    pulseOverlay: "rgba(251, 191, 36, 0.14)",
    dotColor: "#fcd34d",
  },
  vless_ws: {
    idleBg: "linear-gradient(135deg, #24140a 0%, #7c2d12 100%)",
    idleBorder: "rgba(251, 146, 60, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(251, 146, 60, 0.28)",
    idleIconBg: "rgba(249, 115, 22, 0.28)",
    connectedBg: "linear-gradient(135deg, #9a3412 0%, #ea580c 50%, #c2410c 100%)",
    connectedBorder: "rgba(253, 186, 116, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(249, 115, 22, 0.45)",
    connectedIconBg: "#f97316",
    pulseOverlay: "rgba(251, 146, 60, 0.14)",
    dotColor: "#fdba74",
  },
  webrtc: {
    idleBg: "linear-gradient(135deg, #161f0a 0%, #365314 100%)",
    idleBorder: "rgba(163, 230, 53, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(163, 230, 53, 0.26)",
    idleIconBg: "rgba(132, 204, 22, 0.26)",
    connectedBg: "linear-gradient(135deg, #3f6212 0%, #65a30d 50%, #4d7c0f 100%)",
    connectedBorder: "rgba(190, 242, 100, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(132, 204, 22, 0.42)",
    connectedIconBg: "#65a30d",
    pulseOverlay: "rgba(163, 230, 53, 0.14)",
    dotColor: "#bef264",
  },
  ssh: {
    idleBg: "linear-gradient(135deg, #191229 0%, #4c1d95 100%)",
    idleBorder: "rgba(167, 139, 250, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(167, 139, 250, 0.28)",
    idleIconBg: "rgba(139, 92, 246, 0.28)",
    connectedBg: "linear-gradient(135deg, #5b21b6 0%, #7c3aed 50%, #6d28d9 100%)",
    connectedBorder: "rgba(196, 181, 253, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(139, 92, 246, 0.45)",
    connectedIconBg: "#8b5cf6",
    pulseOverlay: "rgba(167, 139, 250, 0.14)",
    dotColor: "#c4b5fd",
  },
  wireguard: {
    idleBg: "linear-gradient(135deg, #240f17 0%, #881337 100%)",
    idleBorder: "rgba(251, 113, 133, 0.55)",
    idleGlow: "0 4px 16px -4px rgba(251, 113, 133, 0.28)",
    idleIconBg: "rgba(244, 63, 94, 0.28)",
    connectedBg: "linear-gradient(135deg, #9f1239 0%, #e11d48 50%, #be123c 100%)",
    connectedBorder: "rgba(253, 164, 175, 0.65)",
    connectedGlow: "0 6px 20px -4px rgba(244, 63, 94, 0.45)",
    connectedIconBg: "#f43f5e",
    pulseOverlay: "rgba(251, 113, 133, 0.14)",
    dotColor: "#fda4af",
  },
};

export function getProtocolPowerTheme(meta: ProtocolMeta): ProtocolPowerTheme {
  return (
    PROTOCOL_POWER_THEMES[meta.id] || {
      idleBg: "linear-gradient(135deg, #1e293b 0%, #334155 100%)",
      idleBorder: meta.border || "rgba(148, 163, 184, 0.45)",
      idleGlow: "0 4px 14px -4px rgba(148, 163, 184, 0.25)",
      idleIconBg: meta.bg || "rgba(148, 163, 184, 0.24)",
      connectedBg: "linear-gradient(135deg, #047857 0%, #059669 50%, #0d9488 100%)",
      connectedBorder: "rgba(110, 231, 183, 0.6)",
      connectedGlow: "0 6px 18px -4px rgba(16, 185, 129, 0.4)",
      connectedIconBg: "#10b981",
      pulseOverlay: "rgba(52, 211, 153, 0.12)",
      dotColor: "#6ee7b7",
    }
  );
}

export function getProtocolUriScheme(protocol?: string | null): string {
  const p = (protocol || "").toLowerCase();
  if (p === "veil" || p === "veil_hybrid") return "veil://";
  if (p === "obscure" || p === "obscure_stealth") return "obscure://";
  if (isHydraProtocol(p)) return "hydra://";
  if (p === "enigma") return "enigma://";
  if (p === "vless" || p === "vless_ws" || p === "webrtc") return "vless://";
  if (p === "shadowtls") return "shadowtls://";
  if (p === "shadowsocks") return "ss://";
  if (p === "ssh") return "ssh://";
  if (p === "tuic") return "tuic://";
  if (p === "awg2") return "awg2://";
  if (p === "wireguard" || p === "wg") return "wireguard://";
  if (p === "amneziawg" || p === "awg_quic" || p === "awg_vless") return "awg://";
  return "hysteria2://";
}

export type VpsDeviceProtocolId =
  | "veil"
  | "obscure"
  | "enigma_v2"
  | "vless"
  | "enigma"
  | "amneziawg"
  | "awg_vless"
  | "wireguard"
  | "hysteria2";

export const VPS_DEVICE_PROTOCOLS: VpsDeviceProtocolId[] = [
  "veil",
  "obscure",
  "enigma_v2",
  "vless",
  "enigma",
  "amneziawg",
  "awg_vless",
  "wireguard",
  "hysteria2",
];

export function isProtocolAvailableInContainer(
  protoKey: VpsDeviceProtocolId,
  container?: { protocols?: string[] }
): boolean {
  if (!container) return false;
  const labels = container.protocols || [];
  const hasAwg31 = labels.includes("Amnezia 3.1");
  const hasVless = labels.includes("VLESS Reality");
  switch (protoKey) {
    case "veil":
      return (
        labels.includes("Veil") ||
        labels.includes("Veil Hybrid") ||
        labels.includes("Veil QUIC")
      );
    case "obscure":
      return (
        labels.includes("Obscure") ||
        labels.includes("Obscure Stealth") ||
        labels.includes("Obscure Stealth H2") ||
        labels.includes("Obscure Split-HTTP")
      );
    case "enigma_v2":
      return labels.includes("Hydra v2") || labels.includes("Enigma v2 Hydra");
    case "vless":
      return hasVless;
    case "enigma":
      return labels.includes("Enigma v1");
    case "amneziawg":
      return hasAwg31;
    case "awg_vless":
      return hasAwg31 && hasVless;
    case "wireguard":
      return labels.includes("WireGuard");
    case "hysteria2":
      return labels.includes("Hysteria 2");
  }
}

export const POPULAR_RU_ANDROID_PACKAGES: readonly string[] = [
  "ru.ozon.app.android",
  "ru.ozon.fintech.finance",
  "ru.ozon.fresh",
  "ru.ozon.ozon_pvz",
  "com.wildberries.ru",
  "ru.sberbankmobile",
  "ru.sberbank.sberbankid",
  "com.idamob.tinkoff.android",
  "ru.tinkoff.investing",
  "ru.alfabank.mobile.android",
  "ru.vtb24.mobilebanking.android",
  "ru.gazprombank.android.mobilebank.app",
  "ru.raiffeisennews",
  "ru.sovcomcard.halva.v1",
  "ru.rostel",
  "ru.gosuslugi.pos",
  "ru.yandex.searchplugin",
  "ru.yandex.yandexmaps",
  "ru.yandex.taxi",
  "ru.yandex.music",
  "ru.yandex.mail",
  "ru.yandex.disk",
  "ru.beru.android",
  "ru.kinopoisk",
  "ru.foodfox.client",
  "com.vkontakte.android",
  "com.vk.vkvideo",
  "com.vk.im",
  "ru.ok.android",
  "ru.mail.mailapp",
  "com.avito.android",
  "ru.dublgis.dgismobile",
  "ru.mts.mymts",
  "ru.megafon.mlk",
  "ru.beeline.services",
  "ru.tele2.mytele2",
  "ru.magnit.app",
  "ru.pyaterochka.app.browser",
  "ru.pochta.app",
  "ru.rzd.pass",
  "ru.rutube.app",
  "ru.vk.store",
];
