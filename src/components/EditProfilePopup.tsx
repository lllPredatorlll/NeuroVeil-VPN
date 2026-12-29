import React from "react";
import { RoutingConfig, VpnProfile } from "../types";
import { generateRandomAwg31Params, getRandomInt, isEnigmaKeybookProtocol, isHydraProtocol, parseIntOrFallback } from "../utils/formatters";
import { invoke } from "@tauri-apps/api/core";
import { Edit3, FileDown, FileText, FolderOpen } from "lucide-react";

export interface EditProfilePopupProps {
  closePopupWindow: (skipDraftRestore?: boolean) => Promise<void>;
  editForm: { id?: string | undefined; name?: string | undefined; protocol?: "hysteria2" | "tuic" | "vless" | "shadowsocks" | "amneziawg" | "awg2" | "awg_quic" | "awg_vless" | "enigma_v2" | "veil" | "obscure" | "wireguard" | "ssh" | "shadowtls" | "vless_ws" | "webrtc" | undefined; server?: string | undefined; port?: number | undefined; vless_port?: number | null | undefined; listen_port?: number | null | undefined; auto_rotate_listen_port?: boolean | null | undefined; original_port?: number | null | undefined; sni?: string | undefined; insecure?: boolean | undefined; password?: string | undefined; uuid?: string | null | undefined; obfs_password?: string | null | undefined; hop_ports?: string | null | undefined; hop_interval?: string | null | undefined; reality_public_key?: string | null | undefined; reality_short_id?: string | null | undefined; reality_flow?: string | null | undefined; ss_method?: string | null | undefined; ss_plugin?: string | null | undefined; ss_plugin_opts?: string | null | undefined; shadowtls_password?: string | null | undefined; shadowtls_sni?: string | null | undefined; ws_path?: string | null | undefined; cdn_host?: string | null | undefined; awg_private_key?: string | null | undefined; awg_public_key?: string | null | undefined; awg_preshared_key?: string | null | undefined; awg_local_address?: string | null | undefined; awg_jc?: number | null | undefined; awg_jmin?: number | null | undefined; awg_jmax?: number | null | undefined; awg_s1?: number | null | undefined; awg_s2?: number | null | undefined; awg_s3?: number | null | undefined; awg_s4?: number | null | undefined; awg_h1?: string | null | undefined; awg_h2?: string | null | undefined; awg_h3?: string | null | undefined; awg_h4?: string | null | undefined; awg_i1?: string | null | undefined; awg_i2?: string | null | undefined; awg_i3?: string | null | undefined; awg_i4?: string | null | undefined; awg_hop_ports?: string | null | undefined; awg_port_probing?: boolean | null | undefined; auto_port_hunting?: boolean | null | undefined; awg_header_protection_key?: string | null | undefined; awg_rekey_after_time?: string | null | undefined; awg_rekey_timeout?: string | null | undefined; awg_reject_after_time?: string | null | undefined; awg_keepalive_timeout?: string | null | undefined; awg_max_handshake_attempts?: string | null | undefined; awg_random_trailers?: boolean | null | undefined; awg_disable_cookies?: boolean | null | undefined; awg_persistent_keepalive?: string | null | undefined; awg_version?: string | null | undefined; tls_fragment?: boolean | null | undefined; up_mbps?: number | undefined; down_mbps?: number | undefined; uri?: string | undefined; ping_ms?: number | null | undefined; pinned_on_pc?: boolean | null | undefined; routing?: (RoutingConfig | null) | undefined; total_up_bytes?: number | undefined; total_down_bytes?: number | undefined; container_id?: string | null | undefined; created_at?: string | null | undefined; multi_group_id?: string | null | undefined; multi_group_name?: string | null | undefined; enigma_keybook?: string | null | undefined; enigma_key_path?: string | null | undefined; enigma_mimic?: string | null | undefined; hydra_relay_url?: string | null | undefined; hydra_max_chunk_kb?: number | null | undefined; hydra_pool_size?: number | null | undefined; awg_local_address_v6?: string | null | undefined; veil_secret?: string | null | undefined; veil_cert_sha256?: string | null | undefined; veil_padding?: boolean | null | undefined; veil_quic_obfs?: boolean | null | undefined; veil_auto_fallback?: boolean | null | undefined; obscure_mode?: "h2" | "split" | string | null | undefined; obscure_relay_url?: string | null | undefined; obscure_chunk_kb?: number | null | undefined; obscure_pool_size?: number | null | undefined; is_premium?: boolean | null | undefined; premium_server_id?: string | null | undefined; premium_country_code?: string | null | undefined; premium_country_name?: string | null | undefined; premium_city?: string | null | undefined; vps_is_active?: boolean | undefined; vps_data_flowing?: boolean | undefined; vps_active_bps?: number | undefined; vps_last_handshake_secs?: number | null | undefined; vps_active_conns?: number | undefined; };
  editModeRaw: boolean;
  editRawConf: string;
  editRawJson: string;
  editSaving: boolean;
  editingProfile: VpnProfile | null;
  handleExportEnigmaKeybook: (profile: VpnProfile) => Promise<void>;
  handleImportEnigmaKeybook: (profileId: string) => Promise<void>;
  handleSaveEditedProfile: () => Promise<void>;
  rawTextFormat: "conf" | "json";
  setEditForm: (value: React.SetStateAction<Partial<VpnProfile>>) => void;
  setEditModeRaw: (value: React.SetStateAction<boolean>) => void;
  setEditRawConf: (value: React.SetStateAction<string>) => void;
  setEditRawJson: (value: React.SetStateAction<string>) => void;
  setRawTextFormat: (value: React.SetStateAction<"conf" | "json">) => void;
  showNotice: (type: "success" | "error" | "info", text: string) => void;
}

export const EditProfilePopup: React.FC<EditProfilePopupProps> = React.memo(({
  closePopupWindow,
  editForm,
  editModeRaw,
  editRawConf,
  editRawJson,
  editSaving,
  editingProfile,
  handleExportEnigmaKeybook,
  handleImportEnigmaKeybook,
  handleSaveEditedProfile,
  rawTextFormat,
  setEditForm,
  setEditModeRaw,
  setEditRawConf,
  setEditRawJson,
  setRawTextFormat,
  showNotice,
}) => {
  return (
          <div className="flex-1 flex flex-col overflow-hidden">
            {!editingProfile ? (
              <div className="flex-1 flex items-center justify-center p-6 text-xs text-slate-400">
                Загрузка параметров конфигурации...
              </div>
            ) : (
              <>
                <div className="px-4 py-3 border-b border-slate-800 bg-[#0b101d] flex items-center justify-between gap-2 shrink-0">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <div className="p-2 rounded-xl bg-cyan-500/10 text-cyan-400 border border-cyan-500/30 shrink-0">
                      <Edit3 className="w-4 h-4" />
                    </div>
                    <div className="min-w-0">
                      <h3 className="text-sm font-bold text-white truncate">
                        {editingProfile.name}
                      </h3>
                      <p className="text-[11px] text-slate-400 truncate">
                        Протокол:{" "}
                        {editingProfile.protocol === "veil"
                          ? "VEIL HYBRID (QUIC/H3 + H2)"
                          : editingProfile.protocol === "obscure"
                          ? "OBSCURE STEALTH (TLS/H2 • SPLIT)"
                          : isHydraProtocol(editingProfile.protocol)
                          ? "ENIGMA v2 HYDRA (TLS 1.3)"
                          : editingProfile.protocol === "awg2"
                          ? "AMNEZIAWG 2.0"
                          : editingProfile.protocol === "awg_quic"
                          ? "AWG + QUIC PRE-WARM"
                          : editingProfile.protocol === "awg_vless"
                          ? "ГИБРИД AWG + REALITY"
                          : editingProfile.protocol === "amneziawg"
                          ? "AMNEZIA 3.1"
                          : editingProfile.protocol.toUpperCase()}{" "}
                        • ID: {editingProfile.id}
                      </p>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={async () => {
                      if (!editModeRaw) {
                        const isAwgOrWg =
                          editingProfile.protocol === "amneziawg" ||
                          editingProfile.protocol === "awg_quic" ||
                          editingProfile.protocol === "awg_vless" ||
                          editingProfile.protocol === "awg2" ||
                          editingProfile.protocol === "wireguard";
                        if (isAwgOrWg) {
                          try {
                            const conf = await invoke<string>("export_awg_conf", {
                              profileId: editingProfile.id,
                              profile: { ...editingProfile, ...editForm },
                            });
                            setEditRawConf(conf);
                          } catch {}
                        }
                        setEditRawJson(JSON.stringify({ ...editingProfile, ...editForm }, null, 2));
                      }
                      setEditModeRaw(!editModeRaw);
                    }}
                    className="px-3 py-1.5 rounded-xl bg-cyan-600/20 hover:bg-cyan-600/30 text-xs font-semibold text-cyan-300 border border-cyan-500/40 flex items-center gap-1.5 transition shrink-0 cursor-pointer"
                  >
                    <FileText className="w-3.5 h-3.5" />
                    {editModeRaw ? "Визуальный редактор" : "Редактировать текст конфига"}
                  </button>
                </div>

                <div className="flex-1 overflow-y-auto p-4 space-y-3.5 custom-scrollbar select-text">
                  {editModeRaw ? (
                    <div className="space-y-3">
                      <div className="flex items-center justify-between flex-wrap gap-2">
                        <div className="flex items-center gap-2">
                          <span className="text-xs text-slate-300 font-bold">Текстовый редактор конфигурации:</span>
                          {(editingProfile.protocol === "amneziawg" ||
                            editingProfile.protocol === "awg_quic" ||
                            editingProfile.protocol === "awg_vless" ||
                            editingProfile.protocol === "awg2" ||
                            editingProfile.protocol === "wireguard") && (
                            <div className="flex items-center gap-1 p-0.5 rounded-lg bg-slate-800 border border-slate-700">
                              <button
                                type="button"
                                onClick={() => setRawTextFormat("conf")}
                                className={`px-2 py-0.5 rounded text-[11px] font-semibold transition cursor-pointer ${
                                  rawTextFormat === "conf" ? "bg-cyan-600 text-white" : "text-slate-400 hover:text-white"
                                }`}
                              >
                                .conf (WireGuard / Amnezia)
                              </button>
                              <button
                                type="button"
                                onClick={() => setRawTextFormat("json")}
                                className={`px-2 py-0.5 rounded text-[11px] font-semibold transition cursor-pointer ${
                                  rawTextFormat === "json" ? "bg-cyan-600 text-white" : "text-slate-400 hover:text-white"
                                }`}
                              >
                                JSON (Sing-box)
                              </button>
                            </div>
                          )}
                        </div>
                        <span className="text-[11px] text-slate-400">
                          {rawTextFormat === "conf" ? "Синтаксис .conf [Interface] / [Peer]" : "Синтаксис JSON"}
                        </span>
                      </div>

                      {rawTextFormat === "conf" ? (
                        <textarea
                          rows={16}
                          value={editRawConf}
                          onChange={(e) => setEditRawConf(e.target.value)}
                          placeholder="[Interface]&#10;PrivateKey = ...&#10;Address = ...&#10;ListenPort = ...&#10;&#10;[Peer]&#10;PublicKey = ...&#10;Endpoint = ..."
                          className="w-full p-3 rounded-xl bg-[#070a12] border border-slate-800 text-xs font-mono text-emerald-300 focus:outline-none focus:border-cyan-500 leading-relaxed"
                        />
                      ) : (
                        <textarea
                          rows={16}
                          value={editRawJson}
                          onChange={(e) => setEditRawJson(e.target.value)}
                          className="w-full p-3 rounded-xl bg-[#070a12] border border-slate-800 text-xs font-mono text-cyan-200 focus:outline-none focus:border-cyan-500 leading-relaxed"
                        />
                      )}
                      <p className="text-[11px] text-slate-400">
                        💡 Вы можете напрямую отредактировать или вставить текст конфигурации. При сохранении параметры будут проверены и применены.
                      </p>
                    </div>
                  ) : (
                    <div className="space-y-3.5">
                      <div className="grid grid-cols-2 gap-3">
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Название профиля</label>
                          <input
                            type="text"
                            value={editForm.name || ""}
                            onChange={(e) => setEditForm({ ...editForm, name: e.target.value })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Сервер / IP</label>
                          <input
                            type="text"
                            value={editForm.server || ""}
                            onChange={(e) => setEditForm({ ...editForm, server: e.target.value })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Порт (сервера)</label>
                          <input
                            type="number"
                            value={editForm.port || 0}
                            onChange={(e) => setEditForm({ ...editForm, port: parseInt(e.target.value, 10) || 0 })}
                            className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                          />
                        </div>
                        <div>
                          <label className="block text-xs text-slate-400 mb-1">Порт прослушивания (Listen Port)</label>
                          <div className="flex items-center gap-1.5">
                            <input
                              type="number"
                              value={editForm.listen_port ?? ""}
                              placeholder="Случайный / не задан"
                              onChange={(e) =>
                                setEditForm({
                                  ...editForm,
                                  listen_port: e.target.value ? parseInt(e.target.value, 10) || null : null,
                                })
                              }
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                            />
                            <button
                              type="button"
                              onClick={() =>
                                setEditForm({
                                  ...editForm,
                                  listen_port: getRandomInt(10000, 47999),
                                })
                              }
                              className="px-2.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs text-cyan-300 shrink-0 transition cursor-pointer"
                              title="Выбрать случайный порт прослушивания"
                            >
                              🎲
                            </button>
                          </div>
                        </div>
                        {(editingProfile.protocol === "amneziawg" ||
                          editingProfile.protocol === "awg_quic" ||
                          editingProfile.protocol === "awg_vless" ||
                          editingProfile.protocol === "awg2" ||
                          editingProfile.protocol === "wireguard") && (
                          <div className="col-span-2">
                            <label className="flex items-center gap-2.5 p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 hover:border-cyan-500/40 cursor-pointer transition">
                              <input
                                type="checkbox"
                                checked={editForm.auto_rotate_listen_port ?? true}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    auto_rotate_listen_port: e.target.checked,
                                  })
                                }
                                className="w-4 h-4 rounded border-slate-700 bg-slate-900 text-cyan-500 focus:ring-cyan-500"
                              />
                              <div>
                                <div className="text-xs font-semibold text-slate-200">
                                  Менять порт прослушивания (ListenPort) при переподключении
                                </div>
                                <div className="text-[10px] text-slate-400">
                                  При нажатии кнопки «Переподключиться» выбирается новый свободный UDP-порт; основная кнопка подключения сохраняет текущий порт
                                </div>
                              </div>
                            </label>
                          </div>
                        )}
                        {!isEnigmaKeybookProtocol(editingProfile.protocol) && (
                          <div
                            className={
                              editingProfile.protocol !== "amneziawg" &&
                              editingProfile.protocol !== "awg_quic" &&
                              editingProfile.protocol !== "awg_vless" &&
                              editingProfile.protocol !== "awg2" &&
                              editingProfile.protocol !== "wireguard"
                                ? "col-span-1"
                                : "col-span-2"
                            }
                          >
                            <label className="block text-xs text-slate-400 mb-1">SNI / Хост маскировки</label>
                            <input
                              type="text"
                              value={editForm.sni || ""}
                              onChange={(e) => setEditForm({ ...editForm, sni: e.target.value })}
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                            />
                          </div>
                        )}
                        {editingProfile.protocol !== "amneziawg" &&
                          editingProfile.protocol !== "awg_quic" &&
                          editingProfile.protocol !== "awg_vless" &&
                          editingProfile.protocol !== "awg2" &&
                          editingProfile.protocol !== "wireguard" &&
                          editingProfile.protocol !== "veil" &&
                          editingProfile.protocol !== "obscure" &&
                          !isEnigmaKeybookProtocol(editingProfile.protocol) && (
                            <div className={editingProfile.protocol === "tuic" ? "col-span-1" : "col-span-2"}>
                              <label className="block text-xs text-slate-400 mb-1">
                                {editingProfile.protocol === "vless"
                                  ? "UUID пользователя"
                                  : "Пароль / Секретный ключ"}
                              </label>
                              <input
                                type="text"
                                value={editForm.password || editForm.uuid || ""}
                                onChange={(e) => {
                                  const val = e.target.value;
                                  if (editingProfile.protocol === "vless") {
                                    setEditForm({ ...editForm, password: val, uuid: val });
                                  } else {
                                    setEditForm({ ...editForm, password: val });
                                  }
                                }}
                                className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          )}
                        {editingProfile.protocol === "tuic" && (
                          <div className="col-span-2">
                            <label className="block text-xs text-slate-400 mb-1">TUIC UUID</label>
                            <input
                              type="text"
                              value={editForm.uuid || ""}
                              onChange={(e) => setEditForm({ ...editForm, uuid: e.target.value })}
                              className="w-full px-3 py-2 rounded-xl bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                            />
                          </div>
                        )}
                      </div>

                      {editingProfile.protocol === "awg_vless" && (
                        <div className="p-3.5 rounded-xl bg-fuchsia-950/20 border border-fuchsia-500/35 space-y-2.5">
                          <div className="text-xs font-bold text-fuchsia-300">
                            Параметры капсулы VLESS Reality Detour (TCP 443):
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Порт VLESS Reality (TCP)</label>
                              <input
                                type="number"
                                value={editForm.vless_port ?? 443}
                                onChange={(e) => setEditForm({ ...editForm, vless_port: parseInt(e.target.value, 10) || 443 })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">UUID VLESS</label>
                              <input
                                type="text"
                                value={editForm.uuid || ""}
                                placeholder="UUID пользователя VLESS"
                                onChange={(e) => setEditForm({ ...editForm, uuid: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Reality Public Key</label>
                              <input
                                type="text"
                                value={editForm.reality_public_key || ""}
                                placeholder="Public Key Reality"
                                onChange={(e) => setEditForm({ ...editForm, reality_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Reality Short ID (sid)</label>
                              <input
                                type="text"
                                value={editForm.reality_short_id || ""}
                                placeholder="0123456789abcdef"
                                onChange={(e) => setEditForm({ ...editForm, reality_short_id: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {(editingProfile.protocol === "amneziawg" ||
                        editingProfile.protocol === "awg_quic" ||
                        editingProfile.protocol === "awg_vless") && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div className="flex items-center justify-between gap-2">
                            <div>
                              <div className="text-xs font-bold text-emerald-400">
                                Параметры Amnezia 3.1 (Header Protection + 32-bit H1-H4):
                              </div>
                              <span className="text-[10px] text-slate-400">
                                Стек обфускации, 32-битные заголовки H1-H4, динамические сдвиги S1-S4 ≥ 12 и Port Hunting
                              </span>
                            </div>
                            <button
                              type="button"
                              onClick={() => {
                                const r = generateRandomAwg31Params();
                                setEditForm({ ...editForm, ...r });
                                showNotice("success", "Параметры Amnezia 3.1 (включая 32-битные H1-H4) рандомизированы!");
                              }}
                              className="px-2.5 py-1 rounded-lg bg-emerald-600/30 hover:bg-emerald-600/50 border border-emerald-500/40 text-[11px] font-semibold text-emerald-300 flex items-center gap-1 transition shrink-0 cursor-pointer"
                            >
                              🎲 Рандомизировать 3.1
                            </button>
                          </div>

                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.0.2/32"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">HeaderProtectionKey (Base64 32 байта)</label>
                              <input
                                type="text"
                                value={editForm.awg_header_protection_key || ""}
                                placeholder="Base64 32 байта"
                                onChange={(e) => setEditForm({ ...editForm, awg_header_protection_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">Диапазон перебора портов (Port Hunting Range)</label>
                              <input
                                type="text"
                                value={editForm.awg_hop_ports || ""}
                                placeholder="20000:65000"
                                onChange={(e) => setEditForm({ ...editForm, awg_hop_ports: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2 grid grid-cols-3 gap-2">
                              <div>
                                <label className="block text-[10px] text-slate-400">Jc (Мусорные пакеты)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jc ?? 5}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jc: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                              <div>
                                <label className="block text-[10px] text-slate-400">Jmin (Мин. размер)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jmin ?? 10}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jmin: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                              <div>
                                <label className="block text-[10px] text-slate-400">Jmax (Макс. размер)</label>
                                <input
                                  type="number"
                                  value={editForm.awg_jmax ?? 50}
                                  onChange={(e) => setEditForm({ ...editForm, awg_jmax: parseIntOrFallback(e.target.value, 0) })}
                                  className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                />
                              </div>
                            </div>

                            <div className="col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-1">Сдвиги пакетов S1 - S4 (Amnezia 3.1: каждый ≥ 12 байт)</label>
                              <div className="grid grid-cols-4 gap-2">
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S1"
                                    value={editForm.awg_s1 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s1: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S1</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S2"
                                    value={editForm.awg_s2 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s2: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S2</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S3"
                                    value={editForm.awg_s3 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s3: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S3</span>
                                </div>
                                <div>
                                  <input
                                    type="number"
                                    placeholder="S4"
                                    value={editForm.awg_s4 ?? 12}
                                    onChange={(e) => setEditForm({ ...editForm, awg_s4: parseIntOrFallback(e.target.value, 0) })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">S4</span>
                                </div>
                              </div>
                            </div>

                            <div className="col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-1">Заголовки H1 - H4 (1, 2, 3, 4)</label>
                              <div className="grid grid-cols-4 gap-2">
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H1"
                                    value={editForm.awg_h1 ?? "1"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h1: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H1</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H2"
                                    value={editForm.awg_h2 ?? "2"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h2: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H2</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H3"
                                    value={editForm.awg_h3 ?? "3"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h3: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H3</span>
                                </div>
                                <div>
                                  <input
                                    type="text"
                                    placeholder="H4"
                                    value={editForm.awg_h4 ?? "4"}
                                    onChange={(e) => setEditForm({ ...editForm, awg_h4: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white text-center font-mono"
                                  />
                                  <span className="text-[9px] text-slate-500 block text-center mt-0.5">H4</span>
                                </div>
                              </div>
                            </div>

                            <div className="col-span-2 pt-1 border-t border-slate-800">
                              <label className="block text-[10px] text-slate-400 mb-1">Таймеры и параметры рукопожатия Amnezia 3.1</label>
                              <div className="grid grid-cols-3 gap-2">
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RekeyAfterTime</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_rekey_after_time ?? ""}
                                    placeholder="100-120"
                                    onChange={(e) => setEditForm({ ...editForm, awg_rekey_after_time: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RekeyTimeout</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_rekey_timeout ?? ""}
                                    placeholder="3-7"
                                    onChange={(e) => setEditForm({ ...editForm, awg_rekey_timeout: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">RejectAfterTime</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_reject_after_time ?? ""}
                                    placeholder="150-180"
                                    onChange={(e) => setEditForm({ ...editForm, awg_reject_after_time: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">KeepaliveTimeout</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_keepalive_timeout ?? ""}
                                    placeholder="5-15"
                                    onChange={(e) => setEditForm({ ...editForm, awg_keepalive_timeout: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">MaxHandshakeAttempts</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_max_handshake_attempts ?? ""}
                                    placeholder="15-20"
                                    onChange={(e) => setEditForm({ ...editForm, awg_max_handshake_attempts: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                                <div>
                                  <span className="text-[9px] text-slate-500 block mb-0.5">PersistentKeepalive</span>
                                  <input
                                    type="text"
                                    value={editForm.awg_persistent_keepalive ?? ""}
                                    placeholder="25-35"
                                    onChange={(e) => setEditForm({ ...editForm, awg_persistent_keepalive: e.target.value })}
                                    className="w-full px-2 py-1 rounded bg-[#0b101d] border border-slate-700 text-xs text-white"
                                  />
                                </div>
                              </div>
                            </div>
                          </div>
                        </div>
                      )}

                      {(editingProfile.protocol === "veil" || editingProfile.protocol === "obscure") && (
                        <div
                          className={`p-3.5 rounded-xl border space-y-3 ${
                            editingProfile.protocol === "obscure"
                              ? "bg-purple-950/20 border-purple-500/35"
                              : "bg-emerald-950/20 border-emerald-500/35"
                          }`}
                        >
                          <div>
                            <div
                              className={`text-xs font-bold ${
                                editingProfile.protocol === "obscure" ? "text-purple-300" : "text-emerald-300"
                              }`}
                            >
                              {editingProfile.protocol === "obscure"
                                ? "Параметры NeuroVeil Obscure Stealth (TLS 1.3 HTTP/2 • Split-HTTP)"
                                : "Параметры NeuroVeil Veil Hybrid (QUIC/H3 BBR + авто-фоллбэк H2)"}
                            </div>
                            <span className="text-[10px] text-slate-400">
                              {editingProfile.protocol === "obscure"
                                ? "Защищённый TCP TLS 1.3 транспорт: H2 Multiplex или Split-HTTP (<10 КБ POST + GET), умный паддинг и опциональный CDN/Relay."
                                : "Высокоскоростной QUIC/HTTP3 (BBR + RFC 9221 UDP Datagram) с мгновенным авто-фоллбэком в TLS 1.3 HTTP/2, Anti-TLS-in-TLS умным паддингом и HTTPS-фасадом."}
                            </span>
                          </div>

                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                            <div className="sm:col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-0.5">
                                Мастер-секрет (HMAC-SHA256, 32 байта Base64URL/Hex)
                              </label>
                              <input
                                type="text"
                                value={editForm.veil_secret || editForm.password || ""}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    veil_secret: e.target.value,
                                    password: e.target.value,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                              />
                            </div>
                            <div className="sm:col-span-2">
                              <label className="block text-[10px] text-slate-400 mb-0.5">
                                SHA-256 отпечаток сертификата VPS (Pinning, опц.)
                              </label>
                              <input
                                type="text"
                                placeholder="64 hex-символа SHA-256 (защита от MITM)"
                                value={editForm.veil_cert_sha256 || ""}
                                onChange={(e) =>
                                  setEditForm({ ...editForm, veil_cert_sha256: e.target.value.trim() })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-cyan-500 focus:outline-none"
                              />
                            </div>

                            {editingProfile.protocol === "obscure" && (
                              <>
                                <div>
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    Режим Obscure
                                  </label>
                                  <select
                                    value={editForm.obscure_mode === "split" ? "split" : "h2"}
                                    onChange={(e) =>
                                      setEditForm({
                                        ...editForm,
                                        obscure_mode: e.target.value === "split" ? "split" : "h2",
                                      })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white focus:border-purple-500 focus:outline-none"
                                  >
                                    <option value="h2">TLS 1.3 HTTP/2 Multiplex</option>
                                    <option value="split">Split-HTTP (&lt;10 КБ / CDN)</option>
                                  </select>
                                </div>
                                <div>
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    Размер чанка Split-HTTP (КБ)
                                  </label>
                                  <input
                                    type="number"
                                    min={2}
                                    max={15}
                                    value={editForm.obscure_chunk_kb ?? 10}
                                    onChange={(e) =>
                                      setEditForm({
                                        ...editForm,
                                        obscure_chunk_kb: Math.max(2, Math.min(15, Number(e.target.value) || 10)),
                                      })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                                  />
                                </div>
                                <div className="sm:col-span-2">
                                  <label className="block text-[10px] text-slate-400 mb-0.5">
                                    CDN / Relay URL (опционально)
                                  </label>
                                  <input
                                    type="text"
                                    placeholder="https://cdn.example.com (опц.)"
                                    value={editForm.obscure_relay_url || ""}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, obscure_relay_url: e.target.value.trim() })
                                    }
                                    className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700/80 text-xs text-white font-mono focus:border-purple-500 focus:outline-none"
                                  />
                                </div>
                              </>
                            )}
                          </div>

                          <div className="flex flex-wrap gap-4 pt-1">
                            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                              <input
                                type="checkbox"
                                checked={editForm.veil_padding ?? true}
                                onChange={(e) => setEditForm({ ...editForm, veil_padding: e.target.checked })}
                              />
                              <span>Anti-TLS-in-TLS Smart Padding</span>
                            </label>
                            <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                              <input
                                type="checkbox"
                                checked={editForm.tls_fragment ?? true}
                                onChange={(e) => setEditForm({ ...editForm, tls_fragment: e.target.checked })}
                              />
                              <span>Фрагментация TCP ClientHello (опц.)</span>
                            </label>
                            {editingProfile.protocol === "veil" && (
                              <>
                                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                                  <input
                                    type="checkbox"
                                    checked={Boolean(editForm.veil_quic_obfs)}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, veil_quic_obfs: e.target.checked })
                                    }
                                  />
                                  <span>Обфускация QUIC Initial (Salamander)</span>
                                </label>
                                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                                  <input
                                    type="checkbox"
                                    checked={editForm.veil_auto_fallback ?? true}
                                    onChange={(e) =>
                                      setEditForm({ ...editForm, veil_auto_fallback: e.target.checked })
                                    }
                                  />
                                  <span>Happy Eyeballs + фоллбэк TLS/H2 и возврат на QUIC</span>
                                </label>
                              </>
                            )}
                          </div>
                        </div>
                      )}

                      {isHydraProtocol(editingProfile.protocol) && (
                        <div className="p-3.5 rounded-xl bg-sky-950/20 border border-sky-500/35 space-y-3">
                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div>
                              <div className="text-xs font-bold text-sky-300">
                                Параметры NeuroVeil Enigma v2 Hydra (TLS 1.3 • Микро-потоки)
                              </div>
                              <span className="text-[10px] text-slate-400">
                                Короткие TLS 1.3 + HTTP/1.1 микро-потоки (&lt;13 КБ/сокет), 16КБ книга .nvkey, пул прогретых соединений и опциональный CDN/Relay.
                              </span>
                            </div>
                            <span
                              className={`text-[10px] px-2 py-0.5 rounded-full border font-mono font-bold shrink-0 ${
                                (editForm.enigma_keybook || editForm.enigma_key_path || "").trim()
                                  ? "bg-emerald-500/15 text-emerald-300 border-emerald-500/40"
                                  : "bg-rose-500/15 text-rose-300 border-rose-500/40"
                              }`}
                            >
                              {(editForm.enigma_keybook || editForm.enigma_key_path || "").trim()
                                ? ".nvkey ✓ (16 384 Б)"
                                : "Нет .nvkey файла"}
                            </span>
                          </div>

                          <div className="p-2.5 rounded-xl bg-[#0b101d] border border-slate-800 flex flex-wrap items-center justify-between gap-2">
                            <div className="min-w-0 flex-1">
                              <div className="text-[11px] font-semibold text-slate-200">
                                Файл ключ-книги (.nvkey)
                              </div>
                              <div className="text-[10px] text-slate-400 font-mono truncate">
                                {editForm.enigma_key_path
                                  ? editForm.enigma_key_path
                                  : editForm.enigma_keybook
                                  ? "Встроена в профиль (Base64 • 16 384 Б)"
                                  : "Файл .nvkey не привязан — импортируйте файл с VPS"}
                              </div>
                            </div>
                            <div className="flex items-center gap-1.5 shrink-0">
                              <button
                                type="button"
                                onClick={() =>
                                  void handleExportEnigmaKeybook({
                                    ...editingProfile,
                                    ...editForm,
                                  } as VpnProfile)
                                }
                                className="px-2.5 py-1.5 rounded-lg bg-sky-600/25 hover:bg-sky-600/40 border border-sky-500/40 text-[11px] font-semibold text-sky-200 flex items-center gap-1 cursor-pointer transition"
                              >
                                <FileDown className="w-3.5 h-3.5" />
                                <span>Экспорт .nvkey</span>
                              </button>
                              <button
                                type="button"
                                onClick={() => void handleImportEnigmaKeybook(editingProfile.id)}
                                className="px-2.5 py-1.5 rounded-lg bg-cyan-600/25 hover:bg-cyan-600/40 border border-cyan-500/40 text-[11px] font-semibold text-cyan-200 flex items-center gap-1 cursor-pointer transition"
                              >
                                <FolderOpen className="w-3.5 h-3.5" />
                                <span>Импорт .nvkey</span>
                              </button>
                            </div>
                          </div>

                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                TLS 1.3 SNI (маскировка)
                              </label>
                              <input
                                type="text"
                                value={editForm.sni ?? ""}
                                placeholder="www.microsoft.com"
                                onChange={(e) => setEditForm({ ...editForm, sni: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                CDN / Relay URL (обход бана IP VPS)
                              </label>
                              <input
                                type="text"
                                value={editForm.hydra_relay_url || ""}
                                placeholder="https://worker.example.com (опц.)"
                                onChange={(e) => setEditForm({ ...editForm, hydra_relay_url: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Лимит на сокет (КБ, 4–12)
                              </label>
                              <input
                                type="number"
                                min={4}
                                max={12}
                                value={editForm.hydra_max_chunk_kb ?? 11}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    hydra_max_chunk_kb: Number(e.target.value) || 11,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Пул TLS-сокетов (2–16)
                              </label>
                              <input
                                type="number"
                                min={2}
                                max={16}
                                value={editForm.hydra_pool_size ?? 6}
                                onChange={(e) =>
                                  setEditForm({
                                    ...editForm,
                                    hydra_pool_size: Number(e.target.value) || 6,
                                  })
                                }
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                WireGuard Private Key {!editForm.awg_private_key && !editForm.password && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Base64 PrivateKey"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                WireGuard Server Public Key {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Base64 PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-sky-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address IPv4</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.8.2/24"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address IPv6 (опц.)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address_v6 || ""}
                                placeholder="fd00:10:8:8::2/64"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address_v6: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "awg2" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div>
                            <div className="text-xs font-bold text-teal-400">Параметры AmneziaWG 2.0:</div>
                            <span className="text-[10px] text-slate-400">
                              Чистая конфигурация (PrivateKey, Address, DNS 1.1.1.1, MTU 1420, PublicKey, PresharedKey, Endpoint)
                            </span>
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                AWG Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.1.2/24"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "wireguard" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-3">
                          <div>
                            <div className="text-xs font-bold text-rose-400">Параметры стандартного WireGuard:</div>
                            <span className="text-[10px] text-slate-400">Чистый протокол WireGuard (без обфускации AWG)</span>
                          </div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Private Key {!editForm.awg_private_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_private_key || editForm.password || ""}
                                placeholder="Вставьте PrivateKey из .conf"
                                onChange={(e) => setEditForm({ ...editForm, awg_private_key: e.target.value, password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">
                                Public Key (Сервер) {!editForm.awg_public_key && <span className="text-amber-400 font-bold ml-1">(обязательно)</span>}
                              </label>
                              <input
                                type="text"
                                value={editForm.awg_public_key || ""}
                                placeholder="Вставьте PublicKey сервера"
                                onChange={(e) => setEditForm({ ...editForm, awg_public_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono focus:border-cyan-500"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Local Address (IP / CIDR)</label>
                              <input
                                type="text"
                                value={editForm.awg_local_address || ""}
                                placeholder="10.8.0.2/32"
                                onChange={(e) => setEditForm({ ...editForm, awg_local_address: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Preshared Key (PSK, опционально)</label>
                              <input
                                type="text"
                                value={editForm.awg_preshared_key || ""}
                                placeholder="Опциональный pre-shared key"
                                onChange={(e) => setEditForm({ ...editForm, awg_preshared_key: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div className="col-span-2">
                              <label className="block text-[11px] text-slate-400 mb-0.5">PersistentKeepalive (секунды)</label>
                              <input
                                type="text"
                                value={editForm.awg_persistent_keepalive || "25"}
                                placeholder="25"
                                onChange={(e) => setEditForm({ ...editForm, awg_persistent_keepalive: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                      {editingProfile.protocol === "hysteria2" && (
                        <div className="p-3.5 rounded-xl bg-slate-900/60 border border-slate-800 space-y-2">
                          <div className="text-xs font-bold text-cyan-400">Параметры Hysteria 2:</div>
                          <div className="grid grid-cols-2 gap-2 text-xs">
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Пароль обфускации Salamander</label>
                              <input
                                type="text"
                                value={editForm.obfs_password || ""}
                                onChange={(e) => setEditForm({ ...editForm, obfs_password: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                            <div>
                              <label className="block text-[11px] text-slate-400 mb-0.5">Port Hopping Range</label>
                              <input
                                type="text"
                                value={editForm.hop_ports || ""}
                                placeholder="20000:65000"
                                onChange={(e) => setEditForm({ ...editForm, hop_ports: e.target.value })}
                                className="w-full px-2.5 py-1.5 rounded-lg bg-[#0b101d] border border-slate-700 text-xs text-white font-mono"
                              />
                            </div>
                          </div>
                        </div>
                      )}

                    </div>
                  )}
                </div>

                <div className="flex justify-end gap-2.5 px-4 py-2.5 border-t border-slate-800 bg-[#0d1322] shrink-0">
                  <button
                    type="button"
                    onClick={() => void closePopupWindow()}
                    className="px-4 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-medium text-slate-300 transition cursor-pointer"
                  >
                    Отмена
                  </button>
                  <button
                    type="button"
                    onClick={handleSaveEditedProfile}
                    disabled={editSaving}
                    className="px-5 py-1.5 rounded-xl bg-cyan-600 hover:bg-cyan-500 disabled:opacity-50 text-xs font-bold text-white shadow-lg shadow-cyan-600/30 transition flex items-center gap-2 cursor-pointer keep-white"
                  >
                    {editSaving ? "Сохранение..." : "Сохранить изменения"}
                  </button>
                </div>
              </>
            )}
          </div>
  );
});
