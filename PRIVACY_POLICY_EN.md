# NeuroVeil VPN Privacy Policy

**Last Updated:** December 22, 2026  
**Developer:** MoDiE Software  
**Product:** NeuroVeil VPN (Windows & Android clients)

This Privacy Policy explains what information is processed when you use **NeuroVeil VPN** ("Application", "Service"), how it is protected, and what rights you have regarding your data.

---

## 1. Core Principle — Strict No-Logs Policy

NeuroVeil VPN is built around user privacy. While using a VPN tunnel, we **do not collect, log, inspect, store, or share with third parties**:
- your browsing history or visited websites;
- the contents of your incoming or outgoing network traffic;
- your DNS queries;
- your source IP addresses or VPN session timestamps on VPN servers.

---

## 2. Data Stored Locally on Your Device

All client settings and diagnostics are stored **strictly locally** on your device (in the `data/` folder on Windows or the app's private sandbox on Android) and are **never sent** to the developer:

- **Profiles and routing rules (`state.json`):** VPN keys/configurations you add, selected apps, domain/IP routing rules, and interface preferences.
- **Self-hosted VPS credentials:** if you use the built-in "VPS Auto-Deploy / VPS Admin" tools, SSH connections are established directly from your device to your own server. On Windows, saved SSH private keys are additionally encrypted using the operating system's **Windows DPAPI**, and SSH server host-key fingerprints are stored locally (`ssh_known_hosts.json`).
- **Local telemetry and diagnostic logs (`telemetry_history.json`, `singbox.log`):** when optional passive diagnostics are enabled, the app locally records session duration, latency, traffic volume, and core exit codes for troubleshooting. This data never leaves your device; you can disable or clear it at any time in Settings.

---

## 3. Data Processed When Using NeuroVeil Premium

If you activate a paid or trial **NeuroVeil Premium** subscription, the client exchanges only the minimum technical data required with the subscription server:

- **Subscription key** (`NV-PREM-...`) — to verify subscription validity and deliver your active VPN configuration;
- **Anonymized device identifier (`device_id`)** — a cryptographic hash (SHA-256) used solely to enforce the active device limit of your plan;
- **Technical device label (`device_name`)** — displayed only so you can manage your linked devices;
- **Subscription plan, status, and expiration date.**

**Payment information:** subscription payments are handled by third-party payment providers. MoDiE Software **never receives or stores** bank card numbers, wallet credentials, or payment details.

---

## 4. System Permissions and Network Components

### Windows
- **TUN Mode (`wintun.dll`), WinpkFilter Mode (`ndisrd.sys`), and System Proxy:** used strictly to route user-selected network traffic through the encrypted tunnel. System proxy settings and packet filters are automatically restored upon disconnect.
- **Third-party VPN conflict detection (optional):** the client may inspect the local list of running VPN/network processes to prevent routing conflicts. This check runs strictly in local memory.

### Android
- **Android `VpnService`:** used exclusively to establish an encrypted device-level VPN tunnel and apply user-configured Split Tunneling rules.
- **Installed apps list (`QUERY_ALL_PACKAGES`):** accessed **strictly locally** on the device so you can select which apps route through or bypass the VPN; the list is **never uploaded** to any external server.

---

## 5. Third-Party Services & External Requests

The Application may initiate direct technical requests to the following external services (only when triggered by the user or required for normal operation):

- **GitHub (`github.com` / `api.github.com`):** when checking for app updates, downloading the `sing-box` core (`Leadaxe/sing-box-lx`), or optionally downloading the official signed `WinpkFilter` driver (`wiresock/ndisapi`).
- **DNS resolvers and connectivity checks:** DNS servers configured by the user (defaulting to `1.1.1.1` over VPN and `77.88.8.8` for direct bypasses) and lightweight latency check endpoints (`cp.cloudflare.com/generate_204`).
- **Self-hosted / third-party VPN servers:** when connecting to your own VPS or third-party servers, traffic handling on the server side is governed by that hosting provider's policies.

---

## 6. Data Security

NeuroVeil VPN uses modern cryptographic protocols and security safeguards to protect connections and local data:
- end-to-end tunnel encryption (TLS 1.3, QUIC/HTTP3, X25519, ChaCha20-Poly1305 / AES-GCM across supported protocols — Veil, Obscure, VLESS Reality, Hysteria 2, AmneziaWG, Hydra v2);
- SSH host-key TOFU pinning to protect against man-in-the-middle attacks;
- Windows DPAPI encryption for locally saved SSH private keys.

---

## 7. Data Retention and Deletion

- **Local data:** you have full control and can delete all settings, keys, diagnostics, and logs at any time via **Settings → Reset Data** or by deleting the `data/` folder (Windows) / clearing app data (Android).
- **Premium subscription records:** retained for the active duration of the subscription and a reasonable post-expiration support window. You may request deletion of your subscription record and linked devices by contacting support.

---

## 8. Children's Privacy

The Application is not intended for children under the age of 13 (or the minimum digital consent age in your jurisdiction). We do not knowingly collect personal information from children.

---

## 9. Changes to This Privacy Policy

The developer may update this Privacy Policy from time to time to reflect new features or legal requirements. The latest version is always published in the project repository and inside the Application with the updated effective date.

---

## 10. Contact

If you have any questions about privacy, data handling, or deletion requests, please contact the developer:

- **Developer:** MoDiE Software
- **Telegram Support:** https://t.me/neuroveil_support
- **Discord Community:** https://discord.gg/A2yFtWwXnu
- **Project Repository:** https://github.com/lllPredatorlll/NeuroVeil-VPN
