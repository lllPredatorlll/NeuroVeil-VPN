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
      ? "HYDRA V2"
      : meta.id === "enigma"
      ? "ENIGMA V1"
      : meta.id === "amneziawg"
      ? "AWG 3.1"
      : meta.id === "awg2"
      ? "AWG 2.0"
      : meta.id === "awg_quic"
      ? "AWG+QUIC"
      : meta.id === "awg_vless"
      ? "AWG+REALITY"
      : meta.id === "vless"
      ? "VLESS"
      : meta.id === "vless_ws"
      ? "VLESS WS"
      : meta.id === "hysteria2"
      ? "HYSTERIA2"
      : meta.id === "tuic"
      ? "TUIC V5"
      : meta.id === "shadowtls"
      ? "SHADOWTLS"
      : meta.id === "shadowsocks"
      ? "SS 2022"
      : meta.id === "webrtc"
      ? "WEBRTC"
      : meta.id === "ssh"
      ? "SSH"
      : meta.id === "wireguard"
      ? "WIREGUARD"
      : meta.label;

  return (
    <span
      style={getProtocolBadgeStyle(meta, lightTheme)}
      title={meta.label}
      className="w-[78px] h-[20px] px-1.5 rounded-md border font-mono text-[9.5px] leading-none font-bold tracking-tight uppercase inline-flex items-center justify-center text-center whitespace-nowrap overflow-hidden shrink-0"
    >
      <span className="truncate">{shortLabel}</span>
    </span>
  );
}
