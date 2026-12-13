import { getProtocolBadgeStyle, getProtocolMeta } from "../utils/protocols";

interface ProtocolBadgeProps {
  protocol: string;
  version?: string | null;
  lightTheme: boolean;
}

export function ProtocolBadge({ protocol, version, lightTheme }: ProtocolBadgeProps) {
  const meta = getProtocolMeta(protocol, version);
  const shortLabel =
    meta.id === "veil"
      ? "VEIL"
      : meta.id === "obscure"
      ? "OBSCURE"
      : meta.id === "enigma_v2"
      ? "HYDRA v2"
      : meta.id === "enigma"
      ? "ENIGMA v1"
      : meta.id === "awg2"
      ? "AWG 2.0"
      : meta.id === "awg_quic"
      ? "AWG + QUIC"
      : meta.id === "awg_vless"
      ? "AWG + Reality"
      : meta.id === "vless_ws"
      ? "Cloudflare WS"
      : meta.id === "webrtc"
      ? "WebRTC Стелс"
      : meta.id === "shadowsocks"
      ? "Shadowsocks"
      : meta.label;

  return (
    <span
      style={getProtocolBadgeStyle(meta, lightTheme)}
      className="px-2.5 py-1 rounded-lg border font-mono text-[10px] font-bold tracking-wider uppercase inline-flex items-center gap-1.5 shrink-0 shadow-sm"
    >
      <span
        style={{
          background: meta.isHybrid ? meta.gradientLine : meta.accent,
        }}
        className="w-1.5 h-1.5 rounded-full shrink-0"
      />
      {shortLabel}
    </span>
  );
}
