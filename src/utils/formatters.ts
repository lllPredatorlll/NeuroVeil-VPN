import pkg from "../../package.json";

export const APP_VERSION: string = pkg.version;
export const APP_BUILD: string = pkg.version.replace(/\D+/g, "") || "0";

export function isHydraProtocol(protocol?: string | null): boolean {
  const p = (protocol || "").trim().toLowerCase();
  return p === "enigma_v2" || p === "hydra" || p === "enigma2";
}

export function isEnigmaKeybookProtocol(protocol?: string | null): boolean {
  return isHydraProtocol(protocol);
}

export function formatHostPort(host: string, port: number): string {
  const clean = (host || "").trim().replace(/^\[|\]$/g, "");
  if (clean.includes(":")) return `[${clean}]:${port}`;
  return `${clean}:${port}`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 Б";
  const k = 1024;
  const sizes = ["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"];
  const i = Math.min(
    sizes.length - 1,
    Math.max(0, Math.floor(Math.log(bytes) / Math.log(k)))
  );
  return `${parseFloat((bytes / Math.pow(k, i)).toFixed(1))} ${sizes[i]}`;
}

export function formatTelemetryDuration(totalSecs: number): string {
  if (!Number.isFinite(totalSecs) || totalSecs <= 0) return "0 с";
  const s = Math.max(0, Math.floor(totalSecs));
  if (s < 60) return `${s} с`;
  const m = Math.floor(s / 60);
  const remS = s % 60;
  if (m < 60) return remS > 0 ? `${m}м ${remS}с` : `${m} м`;
  const h = Math.floor(m / 60);
  const remM = m % 60;
  return remM > 0 ? `${h}ч ${remM}м` : `${h} ч`;
}

export function formatBpsToMbps(bps?: number | null): string {
  if (bps == null || !Number.isFinite(bps) || bps <= 0) return "—";
  return ((bps * 8) / 1_000_000).toFixed(1);
}

export function formatTelemetryTime(iso?: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 19).replace("T", " ");
  return d.toLocaleString("ru-RU", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

export function getRandomInt(min: number, max: number): number {
  return Math.floor(Math.random() * (max - min + 1)) + min;
}

export function getRandomBase64Key(): string {
  const bytes = new Uint8Array(32);
  window.crypto.getRandomValues(bytes);
  let binary = "";
  for (let i = 0; i < bytes.byteLength; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

export function generateRandomAwg31Params() {
  const s1 = getRandomInt(12, 28);
  let s2 = getRandomInt(12, 28);
  if (s1 + 56 === s2) {
    s2 += 1;
  }
  return {
    awg_jc: getRandomInt(4, 7),
    awg_jmin: getRandomInt(10, 25),
    awg_jmax: getRandomInt(45, 75),
    awg_s1: s1,
    awg_s2: s2,
    awg_s3: getRandomInt(12, 28),
    awg_s4: getRandomInt(12, 28),
    awg_h1: String(getRandomInt(100000000, 499999999)),
    awg_h2: String(getRandomInt(500000000, 999999999)),
    awg_h3: String(getRandomInt(1000000000, 1499999999)),
    awg_h4: String(getRandomInt(1500000000, 2140000000)),
    awg_header_protection_key: getRandomBase64Key(),
    awg_preshared_key: getRandomBase64Key(),
    awg_rekey_after_time: `${getRandomInt(90, 110)}-${getRandomInt(115, 140)}`,
    awg_rekey_timeout: `${getRandomInt(2, 4)}-${getRandomInt(5, 8)}`,
    awg_reject_after_time: `${getRandomInt(140, 160)}-${getRandomInt(170, 200)}`,
    awg_keepalive_timeout: `${getRandomInt(4, 7)}-${getRandomInt(12, 18)}`,
    awg_max_handshake_attempts: `${getRandomInt(12, 16)}-${getRandomInt(18, 24)}`,
    awg_persistent_keepalive: `${getRandomInt(20, 25)}-${getRandomInt(30, 40)}`,
    awg_random_trailers: true,
    awg_disable_cookies: true,
  };
}

export function downloadTextFile(filename: string, content: string): void {
  const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function parseIntOrFallback(raw: string, fallback: number): number {
  const trimmed = raw.trim();
  if (!trimmed) return fallback;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isNaN(parsed) ? fallback : parsed;
}

export function parseRoutingListText(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const line of raw.split(/[\r\n]+/)) {
    const trimmedLine = line.trim();
    if (!trimmedLine || trimmedLine.startsWith("#")) continue;
    // Strip inline `# ...` comments preceded by whitespace/comma/semicolon (preserving URL fragments)
    const commentMatch = trimmedLine.search(/[\s,;]#/);
    const uncommented = commentMatch >= 0 ? trimmedLine.slice(0, commentMatch) : trimmedLine;
    for (const part of uncommented.split(/[,;\s]+/)) {
      const clean = part.trim();
      if (!clean || clean.startsWith("#")) continue;
      const key = clean.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(clean);
      }
    }
  }
  return out;
}
