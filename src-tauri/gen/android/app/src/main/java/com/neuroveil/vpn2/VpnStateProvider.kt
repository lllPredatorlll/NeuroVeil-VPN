package com.neuroveil.vpn2

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.Bundle

/**
 * Cross-process IPC bridge hosted in the `:vpn` process so the main UI process
 * (`MainActivity` / `VpnBridgePlugin` / `TileVpnToggleActivity`) can query status,
 * sync tile config, and stop the VPN service without sharing `SharedPreferences` or
 * keeping `NeuroVeilVpnService` tied to the WebView/UI process lifetime.
 */
class VpnStateProvider : ContentProvider() {

    data class StatusSnapshot(
        val connected: Boolean = false,
        val connecting: Boolean = false,
        val tunnelRxConfirmed: Boolean = false,
        val upBytes: Long = 0L,
        val downBytes: Long = 0L,
        val upSpeed: Long = 0L,
        val downSpeed: Long = 0L,
        val logs: List<String> = emptyList(),
        val libboxVersion: String = "libbox Android",
        val lastError: String? = null,
        val profileId: String? = null,
        val profileName: String = "NeuroVeil VPN",
        val protocol: String? = null,
        val hasSavedConfig: Boolean = false,
        val savedProfileName: String = "NeuroVeil VPN",
        val socksPort: Int = 0,
        val localGwPort: Int = 0,
        val veilTransportInfo: String? = null,
        val ipcFailed: Boolean = false,
        val ipcError: String? = null
    )

    companion object {
        private const val METHOD_GET_STATUS = "getStatus"
        private const val METHOD_PREPARE_START = "prepareStart"
        private const val METHOD_STOP_WAIT = "stopWait"
        private const val METHOD_SYNC_TILE_PROFILE = "syncTileProfile"
        private const val METHOD_CLEAR_LOGS = "clearLogs"

        private const val ARG_DRAIN = "drain"
        private const val ARG_PEEK = "peek"

        private const val KEY_CONNECTED = "connected"
        private const val KEY_CONNECTING = "connecting"
        private const val KEY_TUNNEL_RX_CONFIRMED = "tunnelRxConfirmed"
        private const val KEY_UP_BYTES = "upBytes"
        private const val KEY_DOWN_BYTES = "downBytes"
        private const val KEY_UP_SPEED = "upSpeed"
        private const val KEY_DOWN_SPEED = "downSpeed"
        private const val KEY_LOGS = "logs"
        private const val KEY_LIBBOX_VERSION = "libboxVersion"
        private const val KEY_LAST_ERROR = "lastError"
        private const val KEY_PROFILE_ID = "profileId"
        private const val KEY_PROFILE_NAME = "profileName"
        private const val KEY_PROTOCOL = "protocol"
        private const val KEY_HAS_SAVED_CONFIG = "hasSavedConfig"
        private const val KEY_SAVED_PROFILE_NAME = "savedProfileName"
        private const val KEY_SOCKS_PORT = "socksPort"
        private const val KEY_LOCAL_GW_PORT = "localGwPort"
        private const val KEY_VEIL_TRANSPORT_INFO = "veilTransportInfo"
        private const val KEY_CONFIG_JSON = "configJson"

        private val ipcExecutor = java.util.concurrent.Executors.newCachedThreadPool()

        private fun callWithTimeout(
            context: Context,
            method: String,
            arg: String?,
            extras: Bundle?,
            timeoutMs: Long
        ): Pair<Bundle?, String?> {
            val appCtx = context.applicationContext
            val future = ipcExecutor.submit<Pair<Bundle?, String?>> {
                try {
                    val b = appCtx.contentResolver.call(authorityUri(appCtx), method, arg, extras)
                    if (b == null) null to "empty IPC bundle ($method)" else b to null
                } catch (t: Throwable) {
                    null to (t.message?.takeIf { it.isNotBlank() } ?: t.javaClass.simpleName)
                }
            }
            return try {
                future.get(timeoutMs, java.util.concurrent.TimeUnit.MILLISECONDS)
            } catch (t: java.util.concurrent.TimeoutException) {
                future.cancel(true)
                null to "timeout ${timeoutMs}ms ($method)"
            } catch (t: Throwable) {
                future.cancel(true)
                null to (t.cause?.message ?: t.message ?: t.javaClass.simpleName)
            }
        }

        private fun authorityUri(context: Context): Uri =
            Uri.parse("content://${context.packageName}.vpnstate")

        fun queryStatus(context: Context, drainLogs: Boolean): StatusSnapshot {
            val (res, err) = callWithTimeout(
                context,
                METHOD_GET_STATUS,
                if (drainLogs) ARG_DRAIN else ARG_PEEK,
                null,
                3500L
            )
            if (res == null) {
                return StatusSnapshot(ipcFailed = true, ipcError = err)
            }

            return StatusSnapshot(
                connected = res.getBoolean(KEY_CONNECTED, false),
                connecting = res.getBoolean(KEY_CONNECTING, false),
                tunnelRxConfirmed = res.getBoolean(KEY_TUNNEL_RX_CONFIRMED, false),
                upBytes = res.getLong(KEY_UP_BYTES, 0L),
                downBytes = res.getLong(KEY_DOWN_BYTES, 0L),
                upSpeed = res.getLong(KEY_UP_SPEED, 0L),
                downSpeed = res.getLong(KEY_DOWN_SPEED, 0L),
                logs = res.getStringArrayList(KEY_LOGS) ?: emptyList(),
                libboxVersion = res.getString(KEY_LIBBOX_VERSION, "libbox Android"),
                lastError = res.getString(KEY_LAST_ERROR),
                profileId = res.getString(KEY_PROFILE_ID),
                profileName = res.getString(KEY_PROFILE_NAME, "NeuroVeil VPN"),
                protocol = res.getString(KEY_PROTOCOL),
                hasSavedConfig = res.getBoolean(KEY_HAS_SAVED_CONFIG, false),
                savedProfileName = res.getString(KEY_SAVED_PROFILE_NAME, "NeuroVeil VPN"),
                socksPort = res.getInt(KEY_SOCKS_PORT, 0),
                localGwPort = res.getInt(KEY_LOCAL_GW_PORT, 0),
                veilTransportInfo = res.getString(KEY_VEIL_TRANSPORT_INFO),
                ipcFailed = false
            )
        }

        fun prepareStart(
            context: Context,
            configJson: String,
            profileName: String,
            profileId: String,
            protocol: String
        ): Boolean {
            val extras = Bundle().apply {
                putString(KEY_CONFIG_JSON, configJson)
                putString(KEY_PROFILE_NAME, profileName)
                putString(KEY_PROFILE_ID, profileId)
                putString(KEY_PROTOCOL, protocol)
            }
            val (first, _) = callWithTimeout(context, METHOD_PREPARE_START, null, extras, 3500L)
            if (first != null) return true
            val (second, _) = callWithTimeout(context, METHOD_PREPARE_START, null, extras, 2500L)
            return second != null
        }

        fun stopAndWait(context: Context) {
            callWithTimeout(context, METHOD_STOP_WAIT, null, null, 3500L)
        }

        fun stopBeforeUpdate(context: Context) {
            val snap = queryStatus(context, drainLogs = false)
            if (snap.connected || snap.connecting) {
                callWithTimeout(context, METHOD_STOP_WAIT, null, null, 2500L)
            }
        }

        fun syncTileProfile(
            context: Context,
            configJson: String,
            profileName: String,
            profileId: String,
            protocol: String
        ) {
            val extras = Bundle().apply {
                putString(KEY_CONFIG_JSON, configJson)
                putString(KEY_PROFILE_NAME, profileName)
                putString(KEY_PROFILE_ID, profileId)
                putString(KEY_PROTOCOL, protocol)
            }
            callWithTimeout(context, METHOD_SYNC_TILE_PROFILE, null, extras, 2500L)
        }

        fun clearLogs(context: Context) {
            callWithTimeout(context, METHOD_CLEAR_LOGS, null, null, 1500L)
        }
    }

    override fun onCreate(): Boolean = true

    override fun call(method: String, arg: String?, extras: Bundle?): Bundle {
        val ctx = context?.applicationContext ?: return Bundle()
        return when (method) {
            METHOD_GET_STATUS -> {
                NeuroVeilVpnService.refreshTrafficStatsIfNeeded()
                val logs = if (arg == ARG_DRAIN) {
                    ArrayList(NeuroVeilVpnService.drainLogsSnapshot())
                } else {
                    ArrayList()
                }
                val veilInfo = if (NeuroVeilVpnService.isRunning || NeuroVeilVpnService.isConnecting) {
                    VeilNativeBridge.getTransportInfo()
                } else {
                    null
                }
                Bundle().apply {
                    putBoolean(KEY_CONNECTED, NeuroVeilVpnService.isRunning)
                    putBoolean(KEY_CONNECTING, NeuroVeilVpnService.isConnecting)
                    putBoolean(KEY_TUNNEL_RX_CONFIRMED, NeuroVeilVpnService.tunnelRxConfirmed)
                    putLong(KEY_UP_BYTES, NeuroVeilVpnService.upBytes)
                    putLong(KEY_DOWN_BYTES, NeuroVeilVpnService.downBytes)
                    putLong(KEY_UP_SPEED, NeuroVeilVpnService.upSpeed)
                    putLong(KEY_DOWN_SPEED, NeuroVeilVpnService.downSpeed)
                    putStringArrayList(KEY_LOGS, logs)
                    putString(KEY_LIBBOX_VERSION, NeuroVeilVpnService.getLibboxVersionSafe(ctx))
                    putString(KEY_LAST_ERROR, NeuroVeilVpnService.lastError)
                    putString(KEY_PROFILE_ID, NeuroVeilVpnService.currentProfileId)
                    putString(KEY_PROFILE_NAME, NeuroVeilVpnService.currentProfileName)
                    putString(KEY_PROTOCOL, NeuroVeilVpnService.currentProtocol)
                    putBoolean(KEY_HAS_SAVED_CONFIG, NeuroVeilVpnService.hasSavedConfig(ctx))
                    putString(KEY_SAVED_PROFILE_NAME, NeuroVeilVpnService.getSavedProfileName(ctx))
                    putInt(
                        KEY_SOCKS_PORT,
                        if (NeuroVeilVpnService.isRunning) NeuroVeilVpnService.activeLocalSocksPort else 0
                    )
                    putInt(
                        KEY_LOCAL_GW_PORT,
                        if (NeuroVeilVpnService.isRunning || NeuroVeilVpnService.isConnecting) {
                            NeuroVeilVpnService.activeLocalGwPort
                        } else {
                            0
                        }
                    )
                    putString(KEY_VEIL_TRANSPORT_INFO, veilInfo)
                }
            }

            METHOD_PREPARE_START -> {
                val cfg = extras?.getString(KEY_CONFIG_JSON).orEmpty()
                val name = extras?.getString(KEY_PROFILE_NAME).orEmpty().ifBlank { "NeuroVeil VPN" }
                val pid = extras?.getString(KEY_PROFILE_ID).orEmpty()
                val proto = extras?.getString(KEY_PROTOCOL).orEmpty()
                NeuroVeilVpnService.preparePendingStart(ctx, cfg, name, pid, proto)
                Bundle()
            }

            METHOD_STOP_WAIT -> {
                NeuroVeilVpnService.stopActiveServiceAndWait(ctx, 2500L)
                Bundle()
            }

            METHOD_SYNC_TILE_PROFILE -> {
                val cfg = extras?.getString(KEY_CONFIG_JSON).orEmpty()
                val name = extras?.getString(KEY_PROFILE_NAME).orEmpty().ifBlank { "NeuroVeil VPN" }
                val pid = extras?.getString(KEY_PROFILE_ID).orEmpty().trim()
                val proto = extras?.getString(KEY_PROTOCOL).orEmpty().trim()
                if (cfg.isBlank() || pid.isBlank()) {
                    NeuroVeilVpnService.clearSavedProfileConfig(ctx)
                } else {
                    NeuroVeilVpnService.saveLastProfileConfig(ctx, cfg, name, pid, proto)
                }
                NeuroVeilTileService.requestSync(ctx)
                Bundle()
            }

            METHOD_CLEAR_LOGS -> {
                NeuroVeilVpnService.clearLogs()
                Bundle()
            }

            else -> Bundle()
        }
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?
    ): Cursor? = null

    override fun getType(uri: Uri): String? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0
    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?
    ): Int = 0
}
