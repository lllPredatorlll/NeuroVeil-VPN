package com.neuroveil.vpn2

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.DnsResolver
import android.net.IpPrefix
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.ProxyInfo
import android.net.TrafficStats
import android.net.VpnService
import android.os.Build
import android.os.CancellationSignal
import android.os.Handler
import android.os.HandlerThread
import android.os.ParcelFileDescriptor
import android.os.Process
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import io.nekohasekai.libbox.BridgeOptions
import io.nekohasekai.libbox.BridgeSession
import io.nekohasekai.libbox.CommandClient
import io.nekohasekai.libbox.CommandClientHandler
import io.nekohasekai.libbox.CommandClientOptions
import io.nekohasekai.libbox.CommandServer
import io.nekohasekai.libbox.CommandServerHandler
import io.nekohasekai.libbox.ConnectionEvents
import io.nekohasekai.libbox.ConnectionOwner
import io.nekohasekai.libbox.DnsQuery
import io.nekohasekai.libbox.ExchangeContext
import io.nekohasekai.libbox.Func
import io.nekohasekai.libbox.InterfaceUpdateListener
import io.nekohasekai.libbox.Libbox
import io.nekohasekai.libbox.LocalDNSTransport
import io.nekohasekai.libbox.LogIterator
import io.nekohasekai.libbox.NeighborUpdateListener
import io.nekohasekai.libbox.NetworkInterface
import io.nekohasekai.libbox.NetworkInterfaceIterator
import io.nekohasekai.libbox.OutboundGroupIterator
import io.nekohasekai.libbox.OutboundGroupItemIterator
import io.nekohasekai.libbox.OverrideOptions
import io.nekohasekai.libbox.PlatformInterface
import io.nekohasekai.libbox.PlatformUser
import io.nekohasekai.libbox.RoutePrefixIterator
import io.nekohasekai.libbox.SetupOptions
import io.nekohasekai.libbox.ShellSession
import io.nekohasekai.libbox.StatusMessage
import io.nekohasekai.libbox.StringIterator
import io.nekohasekai.libbox.SystemProxyStatus
import io.nekohasekai.libbox.TunOptions
import io.nekohasekai.libbox.WIFIState
import java.io.File
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.UnknownHostException
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import org.json.JSONObject
import io.nekohasekai.libbox.Notification as LibboxNotification

class NeuroVeilVpnService : VpnService() {

    companion object {
        const val ACTION_START = "com.neuroveil.vpn2.ACTION_START"
        const val ACTION_STOP = "com.neuroveil.vpn2.ACTION_STOP"
        const val EXTRA_CONFIG_JSON = "config_json"
        const val EXTRA_PROFILE_NAME = "profile_name"
        const val EXTRA_PROFILE_ID = "profile_id"
        const val EXTRA_PROTOCOL = "protocol"
        const val EXTRA_FROM_TILE = "from_tile"

        private const val PREFS_NAME = "neuroveil_vpn_prefs"
        private const val KEY_LAST_CONFIG_JSON = "last_config_json"
        private const val KEY_LAST_PROFILE_NAME = "last_profile_name"
        private const val KEY_LAST_PROFILE_ID = "last_profile_id"
        private const val KEY_LAST_PROTOCOL = "last_protocol"
        private const val KEY_KEEP_ALIVE = "vpn_keep_alive"
        private const val KEY_LAST_FROM_TILE = "vpn_last_from_tile"
        private const val KEY_LAST_VERSION_CODE = "last_app_version_code"
        private const val LAST_ERROR_FILE_NAME = "vpn_last_error.txt"

        private const val LEGACY_CHANNEL_ID = "neuroveil_vpn_channel"
        private const val LEGACY_CHANNEL_ID_V2 = "neuroveil_vpn_silent_v2"
        private const val CHANNEL_ID = "neuroveil_vpn_silent_v3"
        private const val NOTIF_ID = 2020

        @Volatile var isRunning: Boolean = false
        @Volatile var isConnecting: Boolean = false
        @Volatile var tunnelRxConfirmed: Boolean = false
        @Volatile var currentProfileName: String = "NeuroVeil VPN"
        @Volatile var currentProfileId: String? = null
        @Volatile var currentProtocol: String? = null
        @Volatile var startedFromTile: Boolean = false
        @Volatile var upBytes: Long = 0L
        @Volatile var downBytes: Long = 0L
        @Volatile var upSpeed: Long = 0L
        @Volatile var downSpeed: Long = 0L
        @Volatile var lastError: String? = null
        @Volatile var activeLocalSocksPort: Int = 0
        @Volatile var activeLocalGwPort: Int = 0

        private val libboxInitialized = AtomicBoolean(false)
        private val logsLock = Any()
        private val logBuffer = ArrayDeque<String>(600)

        private val coreLock = Any()
        private val coreExecutor = Executors.newSingleThreadExecutor()
        private var commandServer: CommandServer? = null
        private var commandServerOwner: NeuroVeilVpnService? = null
        private var commandClient: CommandClient? = null
        private var activeEnigmaTunnel: EnigmaClientTunnel? = null
        private var activeHydraTunnel: HydraClientTunnel? = null
        private val stopEpoch = AtomicLong(0L)
        private val startGeneration = AtomicLong(0L)
        private val tunPfdLock = Any()
        @Volatile private var activeTunPfd: ParcelFileDescriptor? = null
        private var activeConfigJson: String? = null
        private var activeEffectiveConfigJson: String? = null

        @Volatile
        private var activeInstance: NeuroVeilVpnService? = null

        fun persistLastError(context: Context, message: String?) {
            runCatching {
                val file = File(context.applicationContext.filesDir, LAST_ERROR_FILE_NAME)
                val clean = message?.trim().orEmpty()
                if (clean.isEmpty()) {
                    if (file.exists()) file.delete()
                } else {
                    file.writeText(clean, Charsets.UTF_8)
                }
            }
        }

        fun readPersistedLastError(context: Context): String? {
            return runCatching {
                val file = File(context.applicationContext.filesDir, LAST_ERROR_FILE_NAME)
                if (!file.exists()) return@runCatching null
                file.readText(Charsets.UTF_8).trim().takeIf { it.isNotEmpty() }
            }.getOrNull()
        }

        private fun recordLastError(context: Context, message: String) {
            val clean = message.trim()
            if (clean.isEmpty()) return
            lastError = clean
            persistLastError(context, clean)
        }

        fun preparePendingStart(
            context: Context,
            configJson: String,
            profileName: String,
            profileId: String,
            protocol: String
        ) {
            startGeneration.incrementAndGet()
            lastError = null
            persistLastError(context, null)
            isRunning = false
            isConnecting = true
            tunnelRxConfirmed = false
            activeLocalGwPort = 0
            upBytes = 0L
            downBytes = 0L
            upSpeed = 0L
            downSpeed = 0L
            currentProfileName = profileName.ifBlank { "NeuroVeil VPN" }
            if (profileId.isNotBlank()) currentProfileId = profileId
            if (protocol.isNotBlank()) currentProtocol = protocol
            if (configJson.isNotBlank()) {
                saveLastProfileConfig(context, configJson, currentProfileName, profileId, protocol)
            }
            NeuroVeilTileService.requestSync(context)
        }

        private fun closeActiveTunPfd() {
            val pfd = synchronized(tunPfdLock) {
                val prev = activeTunPfd
                activeTunPfd = null
                prev
            }
            if (pfd != null) {
                runCatching { pfd.close() }
            }
        }

        private fun forceCloseAnyLeakedTunFds(expectedGen: Long? = null) {
            if (expectedGen != null && expectedGen != startGeneration.get()) {
                return
            }
            closeActiveTunPfd()
            // Emergency fallback ONLY when Go closeService() hangs past timeout:
            // close any remaining /dev/tun descriptor in this :vpn process so Android immediately tears down tun0.
            runCatching {
                val entries = File("/proc/self/fd").list() ?: return@runCatching
                for (name in entries) {
                    if (expectedGen != null && expectedGen != startGeneration.get()) {
                        return@runCatching
                    }
                    val fd = name.toIntOrNull() ?: continue
                    if (fd <= 2) continue
                    val linkTarget = runCatching { Os.readlink("/proc/self/fd/$fd") }.getOrNull() ?: continue
                    if (linkTarget == "/dev/tun" || linkTarget.endsWith("/tun")) {
                        runCatching { ParcelFileDescriptor.adoptFd(fd).close() }
                    }
                }
            }
        }

        private fun closeServiceSafely(srv: CommandServer?, timeoutMs: Long = 1800L) {
            if (srv == null) {
                closeActiveTunPfd()
                return
            }
            val latch = CountDownLatch(1)
            Thread({
                try {
                    srv.closeService()
                } catch (_: Throwable) {
                } finally {
                    latch.countDown()
                }
            }, "nv-close-svc").apply { isDaemon = true }.start()
            val finished = runCatching { latch.await(timeoutMs, TimeUnit.MILLISECONDS) }.getOrDefault(false)
            if (!finished) {
                appendLog("[Android VPN] closeService превысил ${timeoutMs} мс — принудительно закрываю TUN")
                forceCloseAnyLeakedTunFds()
                runCatching { latch.await(600L, TimeUnit.MILLISECONDS) }
            } else {
                // libbox calls dup(tunFd) inside OpenInterface and only closes its duplicated FD on closeService().
                // Always close Android's original ParcelFileDescriptor here so tun0 and the status-bar key icon disappear immediately.
                closeActiveTunPfd()
            }
        }

        private fun setKeepAlive(context: Context, keepAlive: Boolean, fromTile: Boolean? = null) {
            runCatching {
                val ed = context.applicationContext
                    .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                    .edit()
                    .putBoolean(KEY_KEEP_ALIVE, keepAlive)
                if (fromTile != null) {
                    ed.putBoolean(KEY_LAST_FROM_TILE, fromTile)
                }
                ed.commit()
            }
        }

        fun saveLastProfileConfig(
            context: Context,
            configJson: String,
            profileName: String,
            profileId: String?,
            protocol: String?
        ) {
            if (configJson.isBlank()) return
            runCatching {
                context.applicationContext
                    .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                    .edit()
                    .putString(KEY_LAST_CONFIG_JSON, configJson)
                    .putString(KEY_LAST_PROFILE_NAME, profileName.ifBlank { "NeuroVeil VPN" })
                    .putString(KEY_LAST_PROFILE_ID, profileId.orEmpty())
                    .putString(KEY_LAST_PROTOCOL, protocol.orEmpty())
                    .commit()
            }
        }

        fun clearSavedProfileConfig(context: Context) {
            runCatching {
                context.applicationContext
                    .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                    .edit()
                    .remove(KEY_LAST_CONFIG_JSON)
                    .remove(KEY_LAST_PROFILE_NAME)
                    .remove(KEY_LAST_PROFILE_ID)
                    .remove(KEY_LAST_PROTOCOL)
                    .commit()
            }
        }

        fun hasSavedConfig(context: Context): Boolean {
            return runCatching {
                !context.applicationContext
                    .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                    .getString(KEY_LAST_CONFIG_JSON, null)
                    .isNullOrBlank()
            }.getOrDefault(false)
        }

        fun getSavedProfileName(context: Context): String {
            return runCatching {
                context.applicationContext
                    .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                    .getString(KEY_LAST_PROFILE_NAME, "NeuroVeil VPN")
                    ?.ifBlank { "NeuroVeil VPN" } ?: "NeuroVeil VPN"
            }.getOrDefault("NeuroVeil VPN")
        }

        fun startFromTile(context: Context): Boolean {
            val appCtx = context.applicationContext
            if (prepare(appCtx) != null) return false
            val prefs = appCtx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            val cfg = prefs.getString(KEY_LAST_CONFIG_JSON, null)
            if (cfg.isNullOrBlank()) return false
            val name = prefs.getString(KEY_LAST_PROFILE_NAME, "NeuroVeil VPN") ?: "NeuroVeil VPN"
            val pid = prefs.getString(KEY_LAST_PROFILE_ID, "").orEmpty()
            val proto = prefs.getString(KEY_LAST_PROTOCOL, "").orEmpty()

            lastError = null
            isConnecting = true
            setKeepAlive(appCtx, true, fromTile = true)
            val intent = Intent(appCtx, NeuroVeilVpnService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_PROFILE_NAME, name)
                putExtra(EXTRA_PROFILE_ID, pid)
                putExtra(EXTRA_PROTOCOL, proto)
                putExtra(EXTRA_FROM_TILE, true)
            }
            return try {
                ContextCompat.startForegroundService(appCtx, intent)
                NeuroVeilTileService.requestSync(appCtx)
                true
            } catch (e: Throwable) {
                setKeepAlive(appCtx, false)
                isConnecting = false
                lastError = "Не удалось запустить VPN из панели: ${e.message}"
                NeuroVeilTileService.requestSync(appCtx)
                false
            }
        }

        private fun cleanStaleLibboxState(context: Context) {
            runCatching {
                val appCtx = context.applicationContext
                val prefs = appCtx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                val prevVersion = prefs.getInt(KEY_LAST_VERSION_CODE, -1)
                val curVersion = BuildConfig.VERSION_CODE
                val baseDir = File(appCtx.filesDir, "singbox")
                val workDir = File(baseDir, "work")
                val tempDir = File(appCtx.cacheDir, "singbox_tmp")

                val isUpgradeFromLegacy = prevVersion == -1 && (baseDir.exists() || prefs.contains(KEY_LAST_CONFIG_JSON))
                if ((prevVersion != -1 && prevVersion != curVersion) || isUpgradeFromLegacy) {
                    appendLog("[Android VPN] Обнаружено обновление приложения ($prevVersion -> $curVersion) — сброс кэша ядра libbox.")
                    if (baseDir.exists()) {
                        baseDir.deleteRecursively()
                    }
                    if (tempDir.exists()) {
                        tempDir.deleteRecursively()
                    }
                    prefs.edit()
                        .putInt(KEY_LAST_VERSION_CODE, curVersion)
                        .putBoolean(KEY_KEEP_ALIVE, false)
                        .commit()
                } else {
                    if (prevVersion == -1) {
                        prefs.edit().putInt(KEY_LAST_VERSION_CODE, curVersion).apply()
                    }
                    // Always remove orphaned Unix domain sockets / temp artifacts before libbox.setup()
                    // in case a previous `:vpn` process was SIGKILLed mid-tunnel.
                    listOf(baseDir, workDir).forEach { dir ->
                        if (dir.exists() && dir.isDirectory) {
                            dir.listFiles()?.forEach { f ->
                                if (f.name.endsWith(".sock") || f.name == "command.sock" || f.name == "libbox.sock") {
                                    runCatching { f.delete() }
                                }
                            }
                        }
                    }
                    if (tempDir.exists() && tempDir.isDirectory) {
                        tempDir.listFiles()?.forEach { f -> runCatching { f.deleteRecursively() } }
                    }
                }
            }
        }

        fun ensureLibboxSetup(context: Context) {
            if (libboxInitialized.compareAndSet(false, true)) {
                try {
                    cleanStaleLibboxState(context)
                    val baseDir = File(context.filesDir, "singbox")
                    val workDir = File(baseDir, "work")
                    val tempDir = File(context.cacheDir, "singbox_tmp")
                    baseDir.mkdirs()
                    workDir.mkdirs()
                    tempDir.mkdirs()

                    val opts = SetupOptions()
                    opts.basePath = baseDir.absolutePath
                    opts.workingPath = workDir.absolutePath
                    opts.tempPath = tempDir.absolutePath
                    opts.fixAndroidStack = true
                    opts.logMaxLines = 500L
                    opts.debug = false
                    opts.appVersion = BuildConfig.VERSION_NAME
                    Libbox.setup(opts)
                } catch (e: Throwable) {
                    val msg = e.message.orEmpty()
                    if (!msg.contains("already", ignoreCase = true)) {
                        libboxInitialized.set(false)
                    }
                    appendLog("[libbox] setup error: $msg")
                }
            }
        }

        @Volatile private var cachedLibboxVersion: String? = null

        fun getLibboxVersionSafe(context: Context): String {
            cachedLibboxVersion?.let { return it }
            // Never load 84MB libbox.so synchronously on the Binder IPC thread (VpnStateProvider);
            // wait until startOrReloadCore has initialized libbox on coreExecutor.
            if (!libboxInitialized.get()) {
                return "libbox Android"
            }
            return try {
                val ver = "sing-box ${Libbox.version()} (Android libbox)"
                cachedLibboxVersion = ver
                ver
            } catch (_: Throwable) {
                "libbox Android"
            }
        }

        fun appendLog(msg: String) {
            val clean = msg.trimEnd('\r', '\n')
            if (clean.isEmpty()) return
            synchronized(logsLock) {
                if (logBuffer.size >= 2000) {
                    logBuffer.removeFirst()
                }
                logBuffer.addLast(clean)
            }
        }

        fun drainLogsSnapshot(): List<String> {
            val veilLogs = VeilNativeBridge.drainLogs()
            synchronized(logsLock) {
                if (logBuffer.isEmpty() && veilLogs.isEmpty()) return emptyList()
                val out = ArrayList<String>(logBuffer.size + veilLogs.size)
                out.addAll(logBuffer)
                out.addAll(veilLogs)
                logBuffer.clear()
                return out
            }
        }

        fun clearLogs() {
            synchronized(logsLock) {
                logBuffer.clear()
            }
            activeInstance?.lastInterfacesDigest = null
        }

        fun ensureNotificationChannelExists(context: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                runCatching {
                    val mgr = context.applicationContext.getSystemService(NotificationManager::class.java)
                    mgr?.deleteNotificationChannel(LEGACY_CHANNEL_ID)
                    mgr?.deleteNotificationChannel(LEGACY_CHANNEL_ID_V2)
                    if (mgr?.getNotificationChannel(CHANNEL_ID) == null) {
                        val ch = NotificationChannel(
                            CHANNEL_ID,
                            "NeuroVeil VPN (активный туннель)",
                            NotificationManager.IMPORTANCE_LOW
                        ).apply {
                            description = "Постоянное уведомление активного VPN-туннеля"
                            setShowBadge(false)
                            setSound(null, null)
                            enableVibration(false)
                            enableLights(false)
                        }
                        mgr?.createNotificationChannel(ch)
                    }
                }
            }
        }

        fun stopActiveService(context: Context) {
            val appCtx = context.applicationContext
            setKeepAlive(appCtx, false)
            val inst = activeInstance
            if (inst != null) {
                inst.requestStop()
            } else {
                isConnecting = false
                isRunning = false
                tunnelRxConfirmed = false
                startedFromTile = false
                activeLocalSocksPort = 0
                activeLocalGwPort = 0
                upSpeed = 0L
                downSpeed = 0L
                Thread({
                    synchronized(coreLock) {
                        runCatching { commandClient?.disconnect() }
                        commandClient = null
                        closeServiceSafely(commandServer, 1800L)
                        runCatching { commandServer?.close() }
                        commandServer = null
                        commandServerOwner = null
                        runCatching { activeEnigmaTunnel?.stop() }
                        activeEnigmaTunnel = null
                        runCatching { activeHydraTunnel?.stop() }
                        activeHydraTunnel = null
                        VeilNativeBridge.stop()
                        closeActiveTunPfd()
                    }
                }, "nv-vpn-orphan-stop").apply { isDaemon = true }.start()
                val intent = Intent(appCtx, NeuroVeilVpnService::class.java).apply {
                    action = ACTION_STOP
                }
                try {
                    appCtx.stopService(intent)
                } catch (_: Throwable) {}
                NeuroVeilTileService.requestSync(appCtx)
            }
        }

        fun stopActiveServiceAndWait(context: Context, timeoutMs: Long = 4500L) {
            val appCtx = context.applicationContext
            setKeepAlive(appCtx, false)
            val inst = activeInstance
            if (inst != null) {
                inst.stopNowSync(timeoutMs)
            } else {
                isConnecting = false
                isRunning = false
                tunnelRxConfirmed = false
                startedFromTile = false
                activeLocalSocksPort = 0
                activeLocalGwPort = 0
                upBytes = 0L
                downBytes = 0L
                upSpeed = 0L
                downSpeed = 0L
                val myStartGen = startGeneration.get()
                val latch = CountDownLatch(1)
                Thread({
                    try {
                        synchronized(coreLock) {
                            runCatching { commandClient?.disconnect() }
                            commandClient = null
                            closeServiceSafely(commandServer, 1800L)
                            runCatching { commandServer?.close() }
                            commandServer = null
                            commandServerOwner = null
                            runCatching { activeEnigmaTunnel?.stop() }
                            activeEnigmaTunnel = null
                            runCatching { activeHydraTunnel?.stop() }
                            activeHydraTunnel = null
                            VeilNativeBridge.stop()
                            closeActiveTunPfd()
                        }
                    } finally {
                        latch.countDown()
                    }
                }, "nv-vpn-orphan-stop-sync").apply { isDaemon = true }.start()
                val finished = runCatching { latch.await(timeoutMs, TimeUnit.MILLISECONDS) }.getOrDefault(false)
                if (!finished) {
                    forceCloseAnyLeakedTunFds(myStartGen)
                } else {
                    closeActiveTunPfd()
                }
                val intent = Intent(appCtx, NeuroVeilVpnService::class.java).apply {
                    action = ACTION_STOP
                }
                try {
                    appCtx.stopService(intent)
                } catch (_: Throwable) {}
                NeuroVeilTileService.requestSync(appCtx)
            }
        }

        fun refreshTrafficStatsIfNeeded() {
            if (!isRunning) return
            val inst = activeInstance ?: return
            if (inst.hasLibboxTraffic) return
            val startedAt = inst.connectStartedAtMs
            if (startedAt <= 0L || System.currentTimeMillis() - startedAt < 1500L) return
            inst.sampleTrafficStatsFallback(fromPoll = true)
        }
    }

    private val dnsExecutor = Executors.newCachedThreadPool()
    private val networkMonitorThread = HandlerThread("nv-network-monitor").apply { start() }
    private val networkMonitorHandler = Handler(networkMonitorThread.looper)
    private var connectivityManager: ConnectivityManager? = null
    private var defaultNetworkCallback: ConnectivityManager.NetworkCallback? = null
    @Volatile private var interfaceListener: InterfaceUpdateListener? = null
    @Volatile private var currentUnderlyingNetwork: Network? = null
    @Volatile private var lastReportedIfKey: String? = null
    @Volatile private var lastInterfacesDigest: String? = null
    @Volatile private var lastMonitorSummary: String? = null
    @Volatile private var connectStartedAtMs: Long = 0L
    @Volatile private var handshakeDiagLogged: Boolean = false
    private val trafficLock = Any()
    @Volatile private var hasLibboxTraffic: Boolean = false
    @Volatile private var uidBaseRx: Long = -1L
    @Volatile private var uidBaseTx: Long = -1L
    @Volatile private var lastUidRxDelta: Long = 0L
    @Volatile private var lastUidTxDelta: Long = 0L
    @Volatile private var lastUidSampleMs: Long = 0L

    private fun isLocalPortBindable(port: Int): Boolean {
        return runCatching {
            ServerSocket().use { ss ->
                ss.reuseAddress = true
                ss.bind(InetSocketAddress("127.0.0.1", port))
            }
            true
        }.getOrDefault(false)
    }

    private fun findFreeLocalPort(preferred: Int): Int {
        if (preferred > 0 && isLocalPortBindable(preferred)) {
            return preferred
        }
        val candidates = intArrayOf(2081, 2082, 2083, 2084, 2085, 2086, 2087, 2088, 2089, 2090)
        for (p in candidates) {
            if (p != preferred && isLocalPortBindable(p)) {
                return p
            }
        }
        return runCatching {
            ServerSocket().use { ss ->
                ss.reuseAddress = true
                ss.bind(InetSocketAddress("127.0.0.1", 0))
                ss.localPort
            }
        }.getOrDefault(0)
    }

    private fun prepareAndroidConfigWithFreeTunnelPort(configJson: String): Pair<String, Int> {
        return runCatching {
            val root = JSONObject(configJson)
            val inbounds = root.optJSONArray("inbounds") ?: return configJson to 0
            var targetInbound: JSONObject? = null
            for (i in 0 until inbounds.length()) {
                val item = inbounds.optJSONObject(i) ?: continue
                if (item.optString("tag") == "vpn-tunnel-in") {
                    targetInbound = item
                    break
                }
            }
            if (targetInbound == null) return configJson to 0
            val preferred = targetInbound.optInt("listen_port", 2081).takeIf { it > 0 } ?: 2081
            val chosen = findFreeLocalPort(preferred)
            if (chosen <= 0) {
                return stripLocalMixedInbound(configJson) to 0
            }
            if (chosen != preferred) {
                appendLog("[Android VPN] Локальный порт $preferred занят, использую свободный порт $chosen")
                targetInbound.put("listen_port", chosen)
                root.toString() to chosen
            } else {
                configJson to chosen
            }
        }.getOrDefault(configJson to 2081)
    }

    private fun stripLocalMixedInbound(configJson: String): String {
        return runCatching {
            val root = JSONObject(configJson)
            val inbounds = root.optJSONArray("inbounds") ?: return configJson
            val filtered = org.json.JSONArray()
            for (i in 0 until inbounds.length()) {
                val item = inbounds.optJSONObject(i) ?: continue
                if (item.optString("tag") != "vpn-tunnel-in") {
                    filtered.put(item)
                }
            }
            root.put("inbounds", filtered)
            root.toString()
        }.getOrDefault(configJson)
    }

    private fun patchEndpointPeerPort(root: JSONObject, targetTag: String, localPort: Int): Boolean {
        val endpoints = root.optJSONArray("endpoints") ?: return false
        for (i in 0 until endpoints.length()) {
            val ep = endpoints.optJSONObject(i) ?: continue
            if (ep.optString("tag") == targetTag) {
                val peers = ep.optJSONArray("peers")
                if (peers != null && peers.length() > 0) {
                    val peer0 = peers.optJSONObject(0)
                    if (peer0 != null) {
                        peer0.put("address", "127.0.0.1")
                        peer0.put("port", localPort)
                        return true
                    }
                }
                break
            }
        }
        return false
    }

    private fun patchSocksOutboundPort(root: JSONObject, targetTag: String, localPort: Int): Boolean {
        val outbounds = root.optJSONArray("outbounds") ?: return false
        for (i in 0 until outbounds.length()) {
            val ob = outbounds.optJSONObject(i) ?: continue
            if (ob.optString("tag") == targetTag) {
                ob.put("server", "127.0.0.1")
                ob.put("server_port", localPort)
                return true
            }
        }
        return false
    }

    private fun startEnigmaAndRewriteConfig(configJson: String, excludeGwPort: Int = 0): String {
        val root = JSONObject(configJson)
        val enigmaMeta = root.optJSONObject("_neuroveil_enigma")
        root.remove("_neuroveil_enigma")
        val hydraMeta = root.optJSONObject("_neuroveil_hydra")
        root.remove("_neuroveil_hydra")
        val veilMeta = root.optJSONObject("_neuroveil_veil")
        root.remove("_neuroveil_veil")

        if (enigmaMeta != null) {
            val targetTag = enigmaMeta.optString("target_tag", "proxy").ifBlank { "proxy" }
            val server = enigmaMeta.optString("server", "").trim()
            val port = enigmaMeta.optInt("port", 0)
            val mimic = enigmaMeta.optString("mimic", "auto")
            val keybook = enigmaMeta.optString("keybook", "").trim()

            if (server.isEmpty() || port <= 0) {
                throw IllegalStateException("Некорректный адрес/порт сервера Enigma ($server:$port)")
            }
            if (keybook.isEmpty()) {
                throw IllegalStateException("В профиле Enigma отсутствует файл ключа .nvkey")
            }

            val tunnel = EnigmaClientTunnel.start(
                serverHost = server,
                serverPort = port,
                keybookBase64 = keybook,
                mimicStr = mimic,
                protectSocket = { sock -> protect(sock) },
                logFn = { msg -> appendLog(msg) },
                excludePort = excludeGwPort,
            )

            if (!patchEndpointPeerPort(root, targetTag, tunnel.localWgPort)) {
                tunnel.stop()
                throw IllegalStateException("Не найден WireGuard endpoint '$targetTag' для шлюза Enigma")
            }
            activeEnigmaTunnel = tunnel
            activeLocalGwPort = tunnel.localWgPort
        }

        if (hydraMeta != null) {
            val targetTag = hydraMeta.optString("target_tag", "proxy").ifBlank { "proxy" }
            val server = hydraMeta.optString("server", "").trim()
            val port = hydraMeta.optInt("port", 0)
            val sni = hydraMeta.optString("sni", "www.microsoft.com")
            val relayUrl = hydraMeta.optString("relay_url", "")
            val certSha256 = hydraMeta.optString("cert_sha256", "").trim()
            val maxChunkKb = hydraMeta.optInt("max_chunk_kb", 10)
            val poolSize = hydraMeta.optInt("pool_size", 6)
            val keybook = hydraMeta.optString("keybook", "").trim()

            if (server.isEmpty() && relayUrl.trim().isEmpty()) {
                throw IllegalStateException("Некорректный адрес сервера Hydra v2")
            }
            if (port <= 0 && relayUrl.trim().isEmpty()) {
                throw IllegalStateException("Некорректный порт сервера Hydra v2 ($port)")
            }
            if (keybook.isEmpty()) {
                throw IllegalStateException("В профиле Hydra v2 отсутствует ключ .nvkey")
            }

            val tunnel = HydraClientTunnel.start(
                serverHost = server,
                serverPort = port,
                sni = sni,
                relayUrl = relayUrl,
                certSha256 = certSha256,
                maxChunkKb = maxChunkKb,
                poolSizeRaw = poolSize,
                keybookBase64 = keybook,
                protectSocket = { sock -> protect(sock) },
                logFn = { msg -> appendLog(msg) },
                excludePort = excludeGwPort,
            )

            if (!patchEndpointPeerPort(root, targetTag, tunnel.localWgPort)) {
                tunnel.stop()
                throw IllegalStateException("Не найден WireGuard endpoint '$targetTag' для шлюза Hydra v2")
            }
            activeHydraTunnel = tunnel
            activeLocalGwPort = tunnel.localWgPort
        }

        if (veilMeta != null) {
            val targetTag = veilMeta.optString("target_tag", "proxy").ifBlank { "proxy" }
            val proto = veilMeta.optString("protocol", "veil").lowercase()
            val server = veilMeta.optString("server", "").trim()
            val port = veilMeta.optInt("port", 0)
            val relayUrl = veilMeta.optString("relay_url", "").trim()
            val secret = veilMeta.optString("secret", "").trim()

            if (server.isEmpty() && relayUrl.isEmpty()) {
                throw IllegalStateException("Некорректный адрес сервера ${proto.uppercase()}")
            }
            if (port <= 0 && relayUrl.isEmpty()) {
                throw IllegalStateException("Некорректный порт сервера ${proto.uppercase()} ($port)")
            }
            if (secret.isEmpty()) {
                throw IllegalStateException("В профиле ${proto.uppercase()} отсутствует мастер-секрет")
            }

            val localPort = VeilNativeBridge.start(veilMeta)
            if (!patchSocksOutboundPort(root, targetTag, localPort)) {
                VeilNativeBridge.stop()
                throw IllegalStateException("Не найден SOCKS5 outbound '$targetTag' для шлюза ${proto.uppercase()}")
            }
            activeLocalGwPort = localPort
            appendLog("[${if (proto == "obscure") "Obscure Android" else "Veil Android"}] Нативный Rust-шлюз запущен на 127.0.0.1:$localPort -> ${if (relayUrl.isNotEmpty()) relayUrl else "$server:$port"}")
        }

        return root.toString()
    }

    override fun onCreate() {
        super.onCreate()
        activeInstance = this
        connectivityManager = getSystemService(ConnectivityManager::class.java)
        cleanStaleLibboxState(applicationContext)
        ensureNotificationChannel()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val prefs = applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        if (intent?.action == ACTION_STOP) {
            setKeepAlive(applicationContext, false)
            requestStop()
            return START_NOT_STICKY
        }

        if (intent == null) {
            val keepAlive = prefs.getBoolean(KEY_KEEP_ALIVE, false)
            val savedCfg = prefs.getString(KEY_LAST_CONFIG_JSON, null)
            if (!keepAlive || savedCfg.isNullOrBlank() || prepare(applicationContext) != null) {
                setKeepAlive(applicationContext, false)
                isConnecting = false
                isRunning = false
                stopSelf()
                return START_NOT_STICKY
            }
            appendLog("[Android VPN] Восстановление туннеля после перезапуска службы.")
        }

        val configJson = intent?.getStringExtra(EXTRA_CONFIG_JSON)
            ?.takeIf { it.isNotBlank() }
            ?: prefs.getString(KEY_LAST_CONFIG_JSON, null)
        val profileName = intent?.getStringExtra(EXTRA_PROFILE_NAME)?.ifBlank { null }
            ?: prefs.getString(KEY_LAST_PROFILE_NAME, "NeuroVeil VPN")?.ifBlank { "NeuroVeil VPN" }
            ?: "NeuroVeil VPN"
        val profileId = intent?.getStringExtra(EXTRA_PROFILE_ID)?.takeIf { it.isNotBlank() }
            ?: prefs.getString(KEY_LAST_PROFILE_ID, null)?.takeIf { it.isNotBlank() }
        val protocol = intent?.getStringExtra(EXTRA_PROTOCOL)?.takeIf { it.isNotBlank() }
            ?: prefs.getString(KEY_LAST_PROTOCOL, null)?.takeIf { it.isNotBlank() }
        val fromTile = intent?.getBooleanExtra(EXTRA_FROM_TILE, false)
            ?: prefs.getBoolean(KEY_LAST_FROM_TILE, false)

        if (configJson.isNullOrBlank()) {
            setKeepAlive(applicationContext, false)
            lastError = "Пустая конфигурация sing-box"
            isConnecting = false
            isRunning = false
            // Satisfy Android 12+ startForegroundService() contract before stopping self.
            runCatching { startForegroundCompat(buildNotification("NeuroVeil VPN", "Остановка...")) }
            stopForegroundCompat()
            NeuroVeilTileService.requestSync(applicationContext)
            stopSelf()
            return START_NOT_STICKY
        }

        if (isRunning && !isConnecting && fromTile && activeConfigJson == configJson) {
            startedFromTile = fromTile
            currentProfileName = profileName
            if (profileId != null) currentProfileId = profileId
            if (protocol != null) currentProtocol = protocol
            runCatching { startForegroundCompat(buildNotification("Подключён • $profileName", "Туннель активен")) }
            NeuroVeilTileService.requestSync(applicationContext)
            return START_STICKY
        }

        val myStartGen = startGeneration.incrementAndGet()
        startedFromTile = fromTile
        currentProfileName = profileName
        if (profileId != null) currentProfileId = profileId
        if (protocol != null) currentProtocol = protocol
        lastError = null
        persistLastError(applicationContext, null)
        isRunning = false
        isConnecting = true
        tunnelRxConfirmed = false

        try {
            startForegroundCompat(buildNotification("NeuroVeil VPN", profileName))
        } catch (e: Throwable) {
            setKeepAlive(applicationContext, false)
            if (intent != null) {
                recordLastError(applicationContext, "Не удалось запустить фоновый VPN-сервис: ${e.message}")
            }
            isConnecting = false
            isRunning = false
            tunnelRxConfirmed = false
            appendLog("[NeuroVeil Android] Ошибка startForeground (restart=${intent == null}): ${e.message}")
            NeuroVeilTileService.requestSync(applicationContext)
            stopSelf()
            return START_NOT_STICKY
        }

        setKeepAlive(applicationContext, true, fromTile = fromTile)
        saveLastProfileConfig(applicationContext, configJson, profileName, profileId, protocol)
        NeuroVeilTileService.requestSync(applicationContext)
        val startEpoch = stopEpoch.get()

        try {
            coreExecutor.execute {
                startOrReloadCore(configJson, profileName, startEpoch, myStartGen)
            }
        } catch (e: Throwable) {
            setKeepAlive(applicationContext, false)
            recordLastError(applicationContext, "Ошибка очереди запуска VPN: ${e.message}")
            isConnecting = false
            isRunning = false
            tunnelRxConfirmed = false
            stopForegroundCompat()
            NeuroVeilTileService.requestSync(applicationContext)
            stopSelf()
            return START_NOT_STICKY
        }
        return START_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Keep the VPN service running in the background when the UI task is swiped away from Recents.
        appendLog("[Android VPN] Интерфейс приложения закрыт — VPN-соединение удерживается в фоне.")
        super.onTaskRemoved(rootIntent)
    }

    override fun onRevoke() {
        setKeepAlive(applicationContext, false)
        if (isConnecting || isRunning) {
            recordLastError(
                applicationContext,
                "Разрешение VPN было отозвано системой Android (повторите подключение или подтвердите VPN-профиль)"
            )
        }
        appendLog("[Android VPN] Разрешение VPN отозвано системой.")
        stopNowSync(2000L)
        super.onRevoke()
    }

    override fun onDestroy() {
        val wasActiveInstance = (activeInstance === this)
        if (wasActiveInstance) {
            activeInstance = null
            if (isConnecting && lastError.isNullOrBlank()) {
                recordLastError(
                    applicationContext,
                    "Служба VPN была остановлена системой Android во время подключения"
                )
            }
            if (
                isRunning ||
                isConnecting ||
                commandServer != null ||
                activeTunPfd != null ||
                activeEnigmaTunnel != null ||
                activeHydraTunnel != null ||
                defaultNetworkCallback != null
            ) {
                isConnecting = false
                isRunning = false
                tunnelRxConfirmed = false
                stopEpoch.incrementAndGet()
                val myStartGen = startGeneration.get()
                val latch = CountDownLatch(1)
                Thread({
                    try {
                        cleanupCoreSync()
                    } finally {
                        latch.countDown()
                    }
                }, "nv-vpn-destroy").apply { isDaemon = true }.start()
                val finished = runCatching { latch.await(2200L, TimeUnit.MILLISECONDS) }.getOrDefault(false)
                if (!finished) {
                    forceCloseAnyLeakedTunFds(myStartGen)
                } else {
                    closeActiveTunPfd()
                }
            } else {
                runCatching { VeilNativeBridge.stop() }
            }
            stopForegroundCompat()
            startedFromTile = false
            activeLocalSocksPort = 0
            activeLocalGwPort = 0
            NeuroVeilTileService.requestSync(applicationContext)
        }
        runCatching { networkMonitorThread.quitSafely() }
        runCatching { dnsExecutor.shutdownNow() }
        super.onDestroy()
    }

    private fun requestStop() {
        setKeepAlive(applicationContext, false)
        stopEpoch.incrementAndGet()
        isConnecting = false
        isRunning = false
        tunnelRxConfirmed = false
        NeuroVeilTileService.requestSync(applicationContext)
        Thread({
            stopNowSync(3500L)
        }, "nv-vpn-req-stop").apply { isDaemon = true }.start()
    }

    private fun stopNowSync(timeoutMs: Long = 3500L) {
        setKeepAlive(applicationContext, false)
        val myStopEpoch = stopEpoch.incrementAndGet()
        val myStartGen = startGeneration.get()
        isConnecting = false
        val latch = CountDownLatch(1)
        val t = Thread({
            try {
                cleanupCoreSync()
            } finally {
                latch.countDown()
            }
        }, "nv-vpn-stop")
        t.isDaemon = true
        t.start()
        val finished = runCatching { latch.await(timeoutMs, TimeUnit.MILLISECONDS) }.getOrDefault(false)
        if (!finished) {
            forceCloseAnyLeakedTunFds(myStartGen)
        } else {
            closeActiveTunPfd()
        }
        if (myStopEpoch == stopEpoch.get() && myStartGen == startGeneration.get()) {
            isRunning = false
            isConnecting = false
            tunnelRxConfirmed = false
            startedFromTile = false
            activeLocalSocksPort = 0
            activeLocalGwPort = 0
            upBytes = 0L
            downBytes = 0L
            upSpeed = 0L
            downSpeed = 0L
            stopForegroundCompat()
            NeuroVeilTileService.requestSync(applicationContext)
            runCatching { stopSelf() }
        }
    }

    private fun startOrReloadCore(
        configJson: String,
        profileName: String,
        startEpoch: Long,
        myStartGen: Long
    ) {
        synchronized(coreLock) {
            if (startEpoch != stopEpoch.get()) {
                if (myStartGen == startGeneration.get()) {
                    isConnecting = false
                }
                return
            }
            if (myStartGen != startGeneration.get()) {
                return
            }
            val tStart = System.currentTimeMillis()
            try {
                lastError = null
                connectStartedAtMs = tStart
                handshakeDiagLogged = false
                hasLibboxTraffic = false
                tunnelRxConfirmed = false
                val previousGwPort = activeHydraTunnel?.localWgPort
                    ?: activeEnigmaTunnel?.localWgPort
                    ?: activeLocalGwPort
                activeLocalGwPort = 0
                ensureLibboxSetup(applicationContext)

                // Close previous service cleanly via Go first; only force-close TUN FD if Go hangs.
                // Also recreate CommandServer if the Android Service instance changed so PlatformInterface
                // never points at a destroyed Service / shut-down dnsExecutor / dead networkMonitorThread.
                if (commandServer != null) {
                    val tClose0 = System.currentTimeMillis()
                    try {
                        commandClient?.disconnect()
                    } catch (_: Throwable) {}
                    commandClient = null
                    closeServiceSafely(commandServer, 2200L)
                    if (commandServerOwner !== this) {
                        try {
                            commandServer?.close()
                        } catch (_: Throwable) {}
                        commandServer = null
                        commandServerOwner = null
                    }
                    unregisterNetworkMonitor()
                    val dtClose = System.currentTimeMillis() - tClose0
                    if (dtClose > 300L) {
                        appendLog("[Android VPN] Перезапуск ядра (закрытие предыдущей сессии за ${dtClose} мс)")
                    }
                }
                activeEnigmaTunnel?.stop()
                activeEnigmaTunnel = null
                activeHydraTunnel?.stop()
                activeHydraTunnel = null
                VeilNativeBridge.stop()

                if (startEpoch != stopEpoch.get()) {
                    if (myStartGen == startGeneration.get()) {
                        isConnecting = false
                    }
                    return
                }
                if (myStartGen != startGeneration.get()) {
                    return
                }

                val myUid = Process.myUid()
                val initRx = TrafficStats.getUidRxBytes(myUid).let { if (it >= 0L) it else TrafficStats.getTotalRxBytes() }
                val initTx = TrafficStats.getUidTxBytes(myUid).let { if (it >= 0L) it else TrafficStats.getTotalTxBytes() }
                uidBaseRx = initRx.takeIf { it >= 0L } ?: -1L
                uidBaseTx = initTx.takeIf { it >= 0L } ?: -1L
                lastUidRxDelta = 0L
                lastUidTxDelta = 0L
                lastUidSampleMs = System.currentTimeMillis()

                if (commandServer == null) {
                    val srv = Libbox.newCommandServer(ServerHandler(), AndroidPlatformInterface())
                    srv.start()
                    commandServer = srv
                    commandServerOwner = this
                }

                upBytes = 0L
                downBytes = 0L
                upSpeed = 0L
                downSpeed = 0L

                val (preparedJson, chosenPort) = prepareAndroidConfigWithFreeTunnelPort(configJson)
                var effectiveJson = startEnigmaAndRewriteConfig(preparedJson, previousGwPort)
                var effectivePort = chosenPort

                try {
                    commandServer?.startOrReloadService(effectiveJson, OverrideOptions())
                } catch (bindEx: Throwable) {
                    val msg = bindEx.message ?: bindEx.toString()
                    if (msg.contains("address already in use", ignoreCase = true) ||
                        msg.contains("vpn-tunnel-in", ignoreCase = true)
                    ) {
                        appendLog("[Android VPN] Повтор запуска без локального прокси 127.0.0.1:$effectivePort после ошибки: $msg")
                        effectiveJson = stripLocalMixedInbound(effectiveJson)
                        effectivePort = 0
                        closeServiceSafely(commandServer, 1800L)
                        unregisterNetworkMonitor()
                        commandServer?.startOrReloadService(effectiveJson, OverrideOptions())
                    } else {
                        throw bindEx
                    }
                }

                if (startEpoch != stopEpoch.get()) {
                    cleanupCoreSyncLocked()
                    if (myStartGen == startGeneration.get()) {
                        isConnecting = false
                        isRunning = false
                        tunnelRxConfirmed = false
                        stopForegroundCompat()
                        NeuroVeilTileService.requestSync(applicationContext)
                        stopSelf()
                    }
                    return
                }
                if (myStartGen != startGeneration.get()) {
                    return
                }

                activeConfigJson = configJson
                activeEffectiveConfigJson = effectiveJson
                activeLocalSocksPort = effectivePort
                persistLastError(applicationContext, null)
                // Set isRunning=true BEFORE isConnecting=false so status polls never observe an empty gap.
                isRunning = true
                isConnecting = false

                if (commandClient == null) {
                    startCommandClient()
                }

                val dtTotal = System.currentTimeMillis() - tStart
                updateNotification("Подключён • $profileName", "Туннель активен")
                NeuroVeilTileService.requestSync(applicationContext)
                appendLog("[NeuroVeil Android] Подключён профиль: $profileName (${dtTotal} мс)")
            } catch (e: Throwable) {
                val errMsg = e.message?.takeIf { it.isNotBlank() } ?: e.toString()
                appendLog("[NeuroVeil Android] Ошибка запуска ядра: $errMsg")
                if (myStartGen == startGeneration.get()) {
                    recordLastError(applicationContext, errMsg)
                }
                cleanupCoreSyncLocked()
                if (myStartGen == startGeneration.get()) {
                    setKeepAlive(applicationContext, false)
                    isConnecting = false
                    isRunning = false
                    tunnelRxConfirmed = false
                    activeLocalSocksPort = 0
                    activeLocalGwPort = 0
                    stopForegroundCompat()
                    NeuroVeilTileService.requestSync(applicationContext)
                    stopSelf()
                }
            }
        }
    }

    private fun startCommandClient() {
        try {
            val opts = CommandClientOptions().apply {
                addCommand(Libbox.CommandStatus)
                addCommand(Libbox.CommandLog)
                statusInterval = 900_000_000L // 900ms in nanoseconds
            }
            val client = Libbox.newCommandClient(ClientHandler(), opts)
            client.connect()
            commandClient = client
        } catch (e: Throwable) {
            appendLog("[CommandClient] Не удалось подключить поток статистики: ${e.message}")
        }
    }

    private fun cleanupCoreSync() {
        synchronized(coreLock) {
            cleanupCoreSyncLocked()
        }
    }

    private fun cleanupCoreSyncLocked() {
        val diag = lastMonitorSummary
        if (!diag.isNullOrBlank() || lastReportedIfKey != null || lastInterfacesDigest != null) {
            appendLog("[NetworkMonitor] stop-diag: nets=${diag ?: "none"} | default=${lastReportedIfKey ?: "none"} | digest=${lastInterfacesDigest ?: "none"}")
        }
        connectStartedAtMs = 0L
        handshakeDiagLogged = false
        hasLibboxTraffic = false
        tunnelRxConfirmed = false
        isRunning = false
        activeConfigJson = null
        activeEffectiveConfigJson = null
        activeLocalSocksPort = 0
        activeLocalGwPort = 0
        upBytes = 0L
        downBytes = 0L
        upSpeed = 0L
        downSpeed = 0L
        uidBaseRx = -1L
        uidBaseTx = -1L
        lastUidRxDelta = 0L
        lastUidTxDelta = 0L
        lastUidSampleMs = 0L
        try {
            commandClient?.disconnect()
        } catch (_: Throwable) {}
        commandClient = null

        closeServiceSafely(commandServer, 1800L)
        try {
            commandServer?.close()
        } catch (_: Throwable) {}
        commandServer = null
        commandServerOwner = null
        closeActiveTunPfd()

        try {
            activeEnigmaTunnel?.stop()
        } catch (_: Throwable) {}
        activeEnigmaTunnel = null

        try {
            activeHydraTunnel?.stop()
        } catch (_: Throwable) {}
        activeHydraTunnel = null

        VeilNativeBridge.stop()

        unregisterNetworkMonitor()
    }

    private fun unregisterNetworkMonitor() {
        val cb = defaultNetworkCallback
        if (cb != null) {
            try {
                connectivityManager?.unregisterNetworkCallback(cb)
            } catch (_: Throwable) {}
            defaultNetworkCallback = null
        }
        currentUnderlyingNetwork = null
        lastReportedIfKey = null
        lastInterfacesDigest = null
        lastMonitorSummary = null
        interfaceListener = null
    }

    private fun startForegroundCompat(notification: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIF_ID, notification)
        }
    }

    private fun stopForegroundCompat() {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } else {
                @Suppress("DEPRECATION")
                stopForeground(true)
            }
            NotificationManagerCompat.from(this).cancel(NOTIF_ID)
        } catch (_: Throwable) {}
    }

    private fun ensureNotificationChannel() {
        ensureNotificationChannelExists(this)
    }

    private fun buildNotification(title: String, text: String): Notification {
        val pendingFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val contentIntent = runCatching {
            val launchIntent = (packageManager.getLaunchIntentForPackage(packageName)
                ?: Intent(this, MainActivity::class.java)).apply {
                addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or
                        Intent.FLAG_ACTIVITY_CLEAR_TOP or
                        Intent.FLAG_ACTIVITY_SINGLE_TOP
                )
            }
            PendingIntent.getActivity(this, 0, launchIntent, pendingFlags)
        }.getOrNull()

        val notif = NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_qs_tile)
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setSilent(true)
            .setOnlyAlertOnce(true)
            .setAutoCancel(false)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .apply {
                if (contentIntent != null) setContentIntent(contentIntent)
            }
            .build()
        notif.flags = notif.flags or Notification.FLAG_NO_CLEAR or Notification.FLAG_ONGOING_EVENT
        return notif
    }

    private fun updateNotification(title: String, text: String) {
        try {
            if (!NotificationManagerCompat.from(this).areNotificationsEnabled()) {
                return
            }
            val mgr = getSystemService(NotificationManager::class.java)
            mgr?.notify(NOTIF_ID, buildNotification(title, text))
        } catch (_: Throwable) {}
    }

    inner class ServerHandler : CommandServerHandler {
        override fun connectSSHAgent(): Int = -1
        override fun getSystemProxyStatus(): SystemProxyStatus = SystemProxyStatus().apply {
            available = false
            enabled = false
        }
        override fun serviceReload() {
            synchronized(coreLock) {
                val cfg = activeEffectiveConfigJson ?: activeConfigJson ?: return
                commandServer?.startOrReloadService(cfg, OverrideOptions())
            }
        }
        override fun serviceStop() {
            requestStop()
        }
        override fun setSystemProxyEnabled(enabled: Boolean) {}
        override fun triggerNativeCrash() {}
        override fun writeDebugMessage(message: String?) {
            if (!message.isNullOrBlank()) {
                appendLog(message)
            }
        }
    }

    inner class ClientHandler : CommandClientHandler {
        override fun clearLogs() {
            // Do not clear Kotlin startup / NetworkMonitor diagnostics when CommandClient connects.
        }
        override fun connected() {}
        override fun disconnected(message: String?) {
            if (!message.isNullOrBlank()) {
                appendLog("[Core] $message")
            }
            commandClient = null
            if (isRunning && !isConnecting && commandServer != null && activeInstance === this@NeuroVeilVpnService) {
                val gen = startGeneration.get()
                Thread({
                    try {
                        Thread.sleep(1000L)
                    } catch (_: InterruptedException) {
                        return@Thread
                    }
                    synchronized(coreLock) {
                        if (isRunning && !isConnecting && gen == startGeneration.get() && commandClient == null && commandServer != null) {
                            startCommandClient()
                        }
                    }
                }, "nv-cmdclient-reconn").apply { isDaemon = true }.start()
            }
        }
        override fun initializeClashMode(modeList: StringIterator?, currentMode: String?) {}
        override fun setDefaultLogLevel(level: Int) {}
        override fun updateClashMode(newMode: String?) {}
        override fun writeConnectionEvents(events: ConnectionEvents?) {}
        override fun writeDNSQuery(query: DnsQuery?) {}
        override fun writeGroups(groups: OutboundGroupIterator?) {}
        override fun writeLogs(messageList: LogIterator?) {
            if (messageList == null) return
            while (messageList.hasNext()) {
                val entry = messageList.next()
                val msg = entry?.message ?: continue
                appendLog(msg)
            }
        }
        override fun writeOutbounds(outbounds: OutboundGroupItemIterator?) {}
        override fun writeStatus(message: StatusMessage?) {
            if (message == null || !isRunning) return
            val hasLibboxStats = message.trafficAvailable ||
                message.uplinkTotal > 0L ||
                message.downlinkTotal > 0L ||
                message.uplink > 0L ||
                message.downlink > 0L

            if (hasLibboxStats) {
                hasLibboxTraffic = true
                upSpeed = message.uplink.coerceAtLeast(0L)
                downSpeed = message.downlink.coerceAtLeast(0L)
                upBytes = message.uplinkTotal.coerceAtLeast(0L)
                downBytes = message.downlinkTotal.coerceAtLeast(0L)
                if (downBytes > 0L || downSpeed > 0L) {
                    tunnelRxConfirmed = true
                }
            } else if (!hasLibboxTraffic && connectStartedAtMs > 0L && System.currentTimeMillis() - connectStartedAtMs >= 1200L) {
                sampleTrafficStatsFallback(fromPoll = false)
            }
            if (!tunnelRxConfirmed && !handshakeDiagLogged && connectStartedAtMs > 0L
                && System.currentTimeMillis() - connectStartedAtMs >= 10_000L
            ) {
                handshakeDiagLogged = true
                appendLog("[NetworkMonitor] 10s-diag: nets=${lastMonitorSummary ?: "none"} | default=${lastReportedIfKey ?: "none"} | digest=${lastInterfacesDigest ?: "none"}")
            }
        }
    }

    private fun sampleTrafficStatsFallback(fromPoll: Boolean) {
        if (!isRunning || hasLibboxTraffic) return
        synchronized(trafficLock) {
            if (!isRunning || hasLibboxTraffic) return
            val myUid = Process.myUid()
            val curRx = TrafficStats.getUidRxBytes(myUid).let { if (it >= 0L) it else TrafficStats.getTotalRxBytes() }
            val curTx = TrafficStats.getUidTxBytes(myUid).let { if (it >= 0L) it else TrafficStats.getTotalTxBytes() }
            if (curRx < 0L || curTx < 0L) return
            val now = System.currentTimeMillis()
            if (uidBaseRx < 0L || uidBaseTx < 0L) {
                uidBaseRx = curRx
                uidBaseTx = curTx
                lastUidRxDelta = 0L
                lastUidTxDelta = 0L
                lastUidSampleMs = now
                return
            }
            val rxTotal = (curRx - uidBaseRx).coerceAtLeast(0L)
            val txTotal = (curTx - uidBaseTx).coerceAtLeast(0L)
            val elapsedMs = now - lastUidSampleMs
            val minWindow = if (fromPoll) 500L else 350L
            if (lastUidSampleMs > 0L && elapsedMs >= minWindow) {
                val dRx = (rxTotal - lastUidRxDelta).coerceAtLeast(0L)
                val dTx = (txTotal - lastUidTxDelta).coerceAtLeast(0L)
                downSpeed = (dRx * 1000L) / elapsedMs
                upSpeed = (dTx * 1000L) / elapsedMs
                lastUidRxDelta = rxTotal
                lastUidTxDelta = txTotal
                lastUidSampleMs = now
            } else if (lastUidSampleMs <= 0L) {
                lastUidRxDelta = rxTotal
                lastUidTxDelta = txTotal
                lastUidSampleMs = now
            }
            downBytes = rxTotal
            upBytes = txTotal
            if (rxTotal >= 2048L) {
                tunnelRxConfirmed = true
            }
        }
    }

    inner class AndroidPlatformInterface : PlatformInterface {
        override fun usePlatformAutoDetectInterfaceControl(): Boolean = true

        override fun autoDetectInterfaceControl(fd: Int) {
            protect(fd)
        }

        override fun openTun(options: TunOptions): Int {
            val builder = Builder()
                .setSession(currentProfileName)
                .setMtu(if (options.mtu > 0) options.mtu else 1400)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                builder.setMetered(false)
            }

            var hasV4Addr = false
            val inet4 = options.inet4Address
            while (inet4.hasNext()) {
                val p = inet4.next()
                builder.addAddress(p.address(), p.prefix())
                hasV4Addr = true
            }
            if (!hasV4Addr) {
                builder.addAddress("172.19.0.1", 30)
            }

            val inet6 = options.inet6Address
            while (inet6.hasNext()) {
                val p = inet6.next()
                builder.addAddress(p.address(), p.prefix())
            }

            if (options.autoRoute) {
                var hasV4Route = false
                val r4 = options.inet4RouteAddress
                while (r4.hasNext()) {
                    val p = r4.next()
                    builder.addRoute(p.address(), p.prefix())
                    hasV4Route = true
                }
                if (!hasV4Route) {
                    builder.addRoute("0.0.0.0", 0)
                }

                val r6 = options.inet6RouteAddress
                while (r6.hasNext()) {
                    val p = r6.next()
                    builder.addRoute(p.address(), p.prefix())
                }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    applyExcludeRoutes(builder, options.inet4RouteExcludeAddress)
                    applyExcludeRoutes(builder, options.inet6RouteExcludeAddress)
                }
            }

            var hasDns = false
            try {
                val dnsIt = options.dnsServerAddress
                while (dnsIt.hasNext()) {
                    val dns = dnsIt.next()
                    if (!dns.isNullOrBlank()) {
                        builder.addDnsServer(dns)
                        hasDns = true
                    }
                }
            } catch (_: Throwable) {}
            if (!hasDns) {
                builder.addDnsServer("1.1.1.1")
            }

            val includeList = readStringIterator(options.includePackage)
            val excludeList = readStringIterator(options.excludePackage)
            val selfPkg = applicationContext.packageName

            if (includeList.isNotEmpty()) {
                val applied = mutableListOf<String>()
                var missing = 0
                for (pkg in includeList) {
                    if (pkg == selfPkg) continue
                    try {
                        builder.addAllowedApplication(pkg)
                        applied.add(pkg)
                    } catch (_: PackageManager.NameNotFoundException) {
                        missing++
                    } catch (e: Throwable) {
                        appendLog("[Android TUN] Ошибка addAllowedApplication($pkg): ${e.message}")
                    }
                }
                val sample = applied.take(5).joinToString(", ")
                val suffix = if (applied.size > 5) ", +${applied.size - 5}" else ""
                if (applied.isEmpty()) {
                    // Prevent routing loop of our own VPN process when none of the requested packages exist on device.
                    runCatching { builder.addDisallowedApplication(selfPkg) }
                    appendLog("[Android TUN] Внимание: ни одно из ${includeList.size} выбранных приложений не найдено на устройстве; исключаю сам VPN-процесс для защиты от петли.")
                } else {
                    appendLog("[Android TUN] Split (только выбранные): ${applied.size} прил. через VPN (не найдено: $missing)${if (sample.isNotEmpty()) " [$sample$suffix]" else ""}")
                }
            } else {
                val toExclude = LinkedHashSet<String>()
                toExclude.addAll(excludeList)
                toExclude.add(selfPkg)
                val appliedUser = mutableListOf<String>()
                var missing = 0
                for (pkg in toExclude) {
                    try {
                        builder.addDisallowedApplication(pkg)
                        if (pkg != selfPkg) appliedUser.add(pkg)
                    } catch (_: PackageManager.NameNotFoundException) {
                        if (pkg != selfPkg) missing++
                    } catch (e: Throwable) {
                        appendLog("[Android TUN] Ошибка addDisallowedApplication($pkg): ${e.message}")
                    }
                }
                if (excludeList.isNotEmpty()) {
                    val sample = appliedUser.take(5).joinToString(", ")
                    val suffix = if (appliedUser.size > 5) ", +${appliedUser.size - 5}" else ""
                    appendLog("[Android TUN] Split (мимо VPN): исключено ${appliedUser.size} из ${excludeList.size} прил. (не установлено: $missing)${if (sample.isNotEmpty()) " [$sample$suffix]" else ""}")
                }
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q && options.isHTTPProxyEnabled) {
                val host = options.httpProxyServer
                val port = options.httpProxyServerPort
                if (!host.isNullOrBlank() && port > 0) {
                    builder.setHttpProxy(ProxyInfo.buildDirectProxy(host, port))
                }
            }

            val pfd = builder.establish()
                ?: throw IllegalStateException("Не удалось создать TUN-интерфейс (нет разрешения VPN)")
            val prevPfd = synchronized(tunPfdLock) {
                val old = activeTunPfd
                activeTunPfd = pfd
                old
            }
            if (prevPfd != null && prevPfd !== pfd) {
                runCatching { prevPfd.close() }
            }
            // Do NOT call detachFd(): libbox calls dup(fd) inside OpenInterface and only closes its own dup.
            // Keeping ParcelFileDescriptor ownership lets closeActiveTunPfd() close the original FD on stop
            // so Android tears down tun0 and removes the status-bar key icon immediately.
            return pfd.fd
        }

        private fun applyExcludeRoutes(builder: Builder, it: RoutePrefixIterator?) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || it == null) return
            while (it.hasNext()) {
                val p = it.next()
                try {
                    val addr = InetAddress.getByName(p.address())
                    builder.excludeRoute(IpPrefix(addr, p.prefix()))
                } catch (_: Throwable) {}
            }
        }

        private fun readStringIterator(it: StringIterator?): List<String> {
            if (it == null) return emptyList()
            val out = mutableListOf<String>()
            while (it.hasNext()) {
                val s = it.next()
                if (!s.isNullOrBlank()) out.add(s.trim())
            }
            return out
        }

        private fun resolveInterfaceIndexWithSource(
            name: String,
            sysIf: java.net.NetworkInterface?
        ): Pair<Int, String> {
            val sysIdx = runCatching { sysIf?.index ?: 0 }.getOrDefault(0)
            if (sysIdx > 0) return sysIdx to "sys"
            val osIdx = runCatching { Os.if_nametoindex(name) }.getOrDefault(0)
            if (osIdx > 0) return osIdx to "os"
            val synthetic = ((name.hashCode() and 0x7FFF) % 10000) + 10000
            return synthetic to "synth"
        }

        private fun formatValidPrefix(addr: InetAddress?, prefixLen: Int): String? {
            if (addr == null) return null
            val host = addr.hostAddress?.substringBefore('%')?.trim() ?: return null
            if (host.isEmpty()) return null
            val maxPrefix = when (addr) {
                is Inet4Address -> 32
                is Inet6Address -> 128
                else -> return null
            }
            if (prefixLen !in 0..maxPrefix) return null
            return "$host/$prefixLen"
        }

        private fun findBestPhysicalNetwork(cm: ConnectivityManager): Network? {
            val active = cm.activeNetwork
            if (active != null) {
                val caps = cm.getNetworkCapabilities(active)
                val lp = cm.getLinkProperties(active)
                if (caps != null
                    && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                    && !caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                    && lp?.interfaceName?.startsWith("tun") != true
                ) {
                    return active
                }
            }
            @Suppress("DEPRECATION")
            val all = runCatching { cm.allNetworks }.getOrNull() ?: return null
            var internetFallback: Network? = null
            var anyNonVpnFallback: Network? = null
            for (net in all) {
                val caps = cm.getNetworkCapabilities(net) ?: continue
                if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue
                val lp = cm.getLinkProperties(net)
                val ifName = lp?.interfaceName?.trim().orEmpty()
                if (ifName.startsWith("tun") || ifName == "lo") continue
                if (caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                    if (caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)) {
                        return net
                    }
                    if (internetFallback == null) {
                        internetFallback = net
                    }
                } else if (anyNonVpnFallback == null && ifName.isNotEmpty() && !ifName.contains("ims") && !lp?.linkAddresses.isNullOrEmpty()) {
                    anyNonVpnFallback = net
                }
            }
            return internetFallback ?: anyNonVpnFallback
        }

        override fun startDefaultInterfaceMonitor(listener: InterfaceUpdateListener?) {
            unregisterNetworkMonitor()
            interfaceListener = listener
            val cm = connectivityManager ?: return

            val initial = findBestPhysicalNetwork(cm)
            if (initial != null) {
                currentUnderlyingNetwork = initial
                notifyInterfaceChanged(cm, initial)
            } else {
                appendLog("[NetworkMonitor] initial physical network: null")
                runCatching { listener?.updateDefaultInterface("", -1, false, false) }
            }

            val cb = object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    val caps = cm.getNetworkCapabilities(network)
                    if (caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) return
                    currentUnderlyingNetwork = network
                    notifyInterfaceChanged(cm, network, capsArg = caps)
                }

                override fun onLinkPropertiesChanged(network: Network, linkProperties: LinkProperties) {
                    val caps = cm.getNetworkCapabilities(network)
                    if (caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) return
                    if (linkProperties.interfaceName?.startsWith("tun") == true) return
                    currentUnderlyingNetwork = network
                    notifyInterfaceChanged(cm, network, lpArg = linkProperties, capsArg = caps)
                }

                override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                    if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) return
                    if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) return
                    currentUnderlyingNetwork = network
                    notifyInterfaceChanged(cm, network, capsArg = caps)
                }

                override fun onLost(network: Network) {
                    val tracked = currentUnderlyingNetwork
                    if (tracked != null && tracked != network) {
                        return
                    }
                    val next = findBestPhysicalNetwork(cm)
                    currentUnderlyingNetwork = next
                    if (next != null) {
                        notifyInterfaceChanged(cm, next)
                    } else {
                        lastReportedIfKey = null
                        appendLog("[NetworkMonitor] physical network lost -> none")
                        runCatching { interfaceListener?.updateDefaultInterface("", -1, false, false) }
                    }
                }
            }
            defaultNetworkCallback = cb
            try {
                val req = NetworkRequest.Builder()
                    .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                    .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED)
                    .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
                    .build()
                when {
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
                        cm.registerBestMatchingNetworkCallback(req, cb, networkMonitorHandler)
                    }
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.P -> {
                        cm.requestNetwork(req, cb, networkMonitorHandler)
                    }
                    Build.VERSION.SDK_INT >= Build.VERSION_CODES.O -> {
                        cm.registerDefaultNetworkCallback(cb, networkMonitorHandler)
                    }
                    else -> {
                        cm.registerDefaultNetworkCallback(cb)
                    }
                }
            } catch (e: Throwable) {
                appendLog("[NetworkMonitor] error: ${e.message}")
            }
        }

        private fun notifyInterfaceChanged(
            cm: ConnectivityManager,
            network: Network,
            lpArg: LinkProperties? = null,
            capsArg: NetworkCapabilities? = null
        ) {
            runCatching {
                val activeListener = interfaceListener ?: return
                val caps = capsArg ?: cm.getNetworkCapabilities(network)
                if (caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                    return
                }
                for (attempt in 0 until 8) {
                    if (interfaceListener !== activeListener) return
                    val lp = (if (attempt == 0) lpArg else null) ?: cm.getLinkProperties(network)
                    val ifName = lp?.interfaceName?.trim()
                    if (!ifName.isNullOrBlank() && !ifName.startsWith("tun")) {
                        val netIf = runCatching { java.net.NetworkInterface.getByName(ifName) }.getOrNull()
                        val (ifIndex, idxSrc) = resolveInterfaceIndexWithSource(ifName, netIf)
                        val currentCaps = caps ?: cm.getNetworkCapabilities(network)
                        val metered = currentCaps != null &&
                            !currentCaps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                        val key = "$ifName:$ifIndex:$idxSrc:$metered"
                        if (lastReportedIfKey != key) {
                            lastReportedIfKey = key
                            val transportLabel = when {
                                currentCaps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true -> "cellular"
                                currentCaps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true -> "wifi"
                                currentCaps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true -> "ethernet"
                                else -> "other"
                            }
                            appendLog("[NetworkMonitor] default -> $ifName (idx=$ifIndex/$idxSrc, $transportLabel, expensive=$metered, sysIf=${netIf != null})")
                            activeListener.updateDefaultInterface(ifName, ifIndex, metered, false)
                        }
                        return
                    }
                    if (attempt < 7) {
                        try {
                            Thread.sleep(60L)
                        } catch (_: InterruptedException) {
                            return
                        }
                    }
                }
                val finalLp = lpArg ?: cm.getLinkProperties(network)
                appendLog("[NetworkMonitor] unresolved default interface (ifName=${finalLp?.interfaceName})")
            }
        }

        override fun closeDefaultInterfaceMonitor(listener: InterfaceUpdateListener?) {
            unregisterNetworkMonitor()
        }

        private fun buildLibboxInterfaceFromCm(
            name: String,
            lp: LinkProperties,
            caps: NetworkCapabilities,
            sysInterfaces: List<java.net.NetworkInterface>,
            diagNotes: MutableList<String>
        ): NetworkInterface {
            val sysIf = sysInterfaces.find { it.name == name }
                ?: runCatching { java.net.NetworkInterface.getByName(name) }.getOrNull()
            val (ifIndex, idxSrc) = resolveInterfaceIndexWithSource(name, sysIf)

            val addrSet = LinkedHashSet<String>()
            for (la in lp.linkAddresses) {
                formatValidPrefix(la.address, la.prefixLength)?.let { addrSet.add(it) }
            }
            if (sysIf != null) {
                runCatching {
                    for (ia in sysIf.interfaceAddresses) {
                        formatValidPrefix(ia.address, ia.networkPrefixLength.toInt())?.let { addrSet.add(it) }
                    }
                }
            }

            var dumpFlags = OsConstants.IFF_UP or OsConstants.IFF_RUNNING
            if (sysIf != null) {
                if (runCatching { sysIf.isLoopback }.getOrDefault(false)) {
                    dumpFlags = dumpFlags or OsConstants.IFF_LOOPBACK
                }
                if (runCatching { sysIf.isPointToPoint }.getOrDefault(false)) {
                    dumpFlags = dumpFlags or OsConstants.IFF_POINTOPOINT
                }
                if (runCatching { sysIf.supportsMulticast() }.getOrDefault(false)) {
                    dumpFlags = dumpFlags or OsConstants.IFF_MULTICAST
                }
            } else if (caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)) {
                dumpFlags = dumpFlags or OsConstants.IFF_POINTOPOINT
            } else {
                dumpFlags = dumpFlags or OsConstants.IFF_MULTICAST
            }

            val lpMtu = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) lp.mtu else 0
            val sysMtu = runCatching { sysIf?.mtu ?: 0 }.getOrDefault(0)
            val resolvedMtu = when {
                lpMtu > 0 -> lpMtu
                sysMtu > 0 -> sysMtu
                else -> 1500
            }

            val dnsList = lp.dnsServers.mapNotNull {
                it.hostAddress?.substringBefore('%')?.takeIf(String::isNotBlank)
            }
            val gwList = lp.routes
                .filter { it.destination?.prefixLength == 0 }
                .mapNotNull { it.gateway }
                .filterNot { it.isAnyLocalAddress }
                .mapNotNull { it.hostAddress?.substringBefore('%')?.takeIf(String::isNotBlank) }

            diagNotes.add("$name#$ifIndex/$idxSrc(addrs=${addrSet.size},mtu=$resolvedMtu,inet=${caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)},val=${caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)})")

            return NetworkInterface().apply {
                this.name = name
                this.index = ifIndex
                this.mtu = resolvedMtu
                this.type = when {
                    caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> Libbox.InterfaceTypeWIFI
                    caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> Libbox.InterfaceTypeCellular
                    caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> Libbox.InterfaceTypeEthernet
                    else -> Libbox.InterfaceTypeOther
                }
                this.addresses = ListStringIterator(addrSet.toList())
                this.flags = dumpFlags
                this.dnsServer = ListStringIterator(dnsList)
                this.gateway = ListStringIterator(gwList)
                this.metered = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            }
        }

        override fun getInterfaces(): NetworkInterfaceIterator {
            val list = mutableListOf<NetworkInterface>()
            val sysInterfaces = runCatching {
                java.net.NetworkInterface.getNetworkInterfaces()?.toList().orEmpty()
            }.getOrDefault(emptyList())
            val cm = connectivityManager
            val diagNotes = mutableListOf<String>()

            if (cm != null) {
                try {
                    val candidateNetworks = LinkedHashSet<Network>()
                    currentUnderlyingNetwork?.let { candidateNetworks.add(it) }
                    cm.activeNetwork?.let { candidateNetworks.add(it) }
                    @Suppress("DEPRECATION")
                    runCatching { cm.allNetworks }.getOrNull()?.let { nets ->
                        candidateNetworks.addAll(nets)
                    }

                    val seenNames = HashSet<String>()
                    for (network in candidateNetworks) {
                        val lp = cm.getLinkProperties(network)
                        val caps = cm.getNetworkCapabilities(network)
                        if (lp == null || caps == null) {
                            diagNotes.add("skip(lp=${lp != null},caps=${caps != null})")
                            continue
                        }
                        val name = lp.interfaceName?.trim().orEmpty()
                        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) {
                            diagNotes.add("vpn(${name.ifEmpty { "?" }})")
                            continue
                        }
                        if (!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                            diagNotes.add("noInet(${name.ifEmpty { "?" }},addrs=${lp.linkAddresses.size})")
                            continue
                        }
                        if (name.isEmpty() || name.startsWith("tun") || name == "lo") {
                            diagNotes.add("badName(${name.ifEmpty { "?" }})")
                            continue
                        }
                        if (!seenNames.add(name)) continue
                        list.add(buildLibboxInterfaceFromCm(name, lp, caps, sysInterfaces, diagNotes))
                    }

                    if (list.isEmpty()) {
                        for (network in candidateNetworks) {
                            val lp = cm.getLinkProperties(network) ?: continue
                            val caps = cm.getNetworkCapabilities(network) ?: continue
                            if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) continue
                            val name = lp.interfaceName?.trim().orEmpty()
                            if (name.isEmpty() || name.startsWith("tun") || name == "lo" || name.contains("ims")) continue
                            if (lp.linkAddresses.isEmpty()) continue
                            if (!seenNames.add(name)) continue
                            list.add(buildLibboxInterfaceFromCm(name, lp, caps, sysInterfaces, diagNotes))
                        }
                    }
                } catch (e: Throwable) {
                    diagNotes.add("cmErr=${e.message}")
                    appendLog("[NetworkMonitor] getInterfaces cm error: ${e.message}")
                }
            }

            if (list.isEmpty()) {
                try {
                    for (sysIf in sysInterfaces) {
                        val name = sysIf.name ?: continue
                        if (name.startsWith("tun") || runCatching { sysIf.isLoopback }.getOrDefault(false)) {
                            continue
                        }
                        if (!runCatching { sysIf.isUp }.getOrDefault(false)) continue
                        val (ifIndex, idxSrc) = resolveInterfaceIndexWithSource(name, sysIf)

                        val addrSet = LinkedHashSet<String>()
                        for (ia in sysIf.interfaceAddresses) {
                            formatValidPrefix(ia.address, ia.networkPrefixLength.toInt())?.let { addrSet.add(it) }
                        }
                        if (addrSet.isEmpty()) continue
                        var dumpFlags = OsConstants.IFF_UP or OsConstants.IFF_RUNNING
                        if (runCatching { sysIf.isPointToPoint }.getOrDefault(false)) {
                            dumpFlags = dumpFlags or OsConstants.IFF_POINTOPOINT
                        }
                        if (runCatching { sysIf.supportsMulticast() }.getOrDefault(false)) {
                            dumpFlags = dumpFlags or OsConstants.IFF_MULTICAST
                        }
                        diagNotes.add("sys:$name#$ifIndex/$idxSrc(addrs=${addrSet.size})")
                        val lbIf = NetworkInterface().apply {
                            this.name = name
                            this.index = ifIndex
                            this.mtu = runCatching { sysIf.mtu }.getOrDefault(0).takeIf { it > 0 } ?: 1500
                            this.type = when {
                                name.startsWith("wlan") -> Libbox.InterfaceTypeWIFI
                                name.contains("rmnet") || name.contains("ccmni") -> Libbox.InterfaceTypeCellular
                                name.startsWith("eth") -> Libbox.InterfaceTypeEthernet
                                else -> Libbox.InterfaceTypeOther
                            }
                            this.addresses = ListStringIterator(addrSet.toList())
                            this.flags = dumpFlags
                            this.metered = name.contains("rmnet") || name.contains("ccmni")
                        }
                        list.add(lbIf)
                    }
                } catch (_: Throwable) {}
            }

            lastMonitorSummary = if (diagNotes.isEmpty()) {
                "none(sys=${sysInterfaces.size})"
            } else {
                diagNotes.joinToString(",") + ";sys=${sysInterfaces.size}"
            }

            val digest = if (list.isEmpty()) {
                "EMPTY($lastMonitorSummary)"
            } else {
                list.joinToString("; ") { "${it.name}#${it.index}[t=${it.type},mtu=${it.mtu},exp=${it.metered}]" }
            }
            if (lastInterfacesDigest != digest) {
                lastInterfacesDigest = digest
                appendLog("[NetworkMonitor] getInterfaces -> $digest")
            }

            return object : NetworkInterfaceIterator {
                private var idx = 0
                override fun hasNext(): Boolean = idx < list.size
                override fun next(): NetworkInterface = list.getOrElse(idx++) { NetworkInterface() }
            }
        }

        private val localDnsTransport = object : LocalDNSTransport {
            private val RCODE_SERVFAIL = 2
            private val RCODE_NXDOMAIN = 3

            override fun raw(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q

            override fun exchange(ctx: ExchangeContext, message: ByteArray) {
                val dn = currentUnderlyingNetwork
                    ?: connectivityManager?.let { findBestPhysicalNetwork(it) }
                if (dn == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || dnsExecutor.isShutdown) {
                    runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                    return
                }
                val completed = AtomicBoolean(false)
                val latch = CountDownLatch(1)
                val signal = CancellationSignal()
                ctx.onCancel(Func {
                    signal.cancel()
                    completed.set(true)
                    latch.countDown()
                })
                try {
                    DnsResolver.getInstance().rawQuery(
                        dn,
                        message,
                        DnsResolver.FLAG_NO_RETRY,
                        dnsExecutor,
                        signal,
                        object : DnsResolver.Callback<ByteArray> {
                            override fun onAnswer(answer: ByteArray, rcode: Int) {
                                try {
                                    if (completed.compareAndSet(false, true)) {
                                        if (rcode == 0) {
                                            ctx.rawSuccess(answer)
                                        } else {
                                            ctx.errorCode(rcode)
                                        }
                                    }
                                } catch (_: Throwable) {
                                } finally {
                                    latch.countDown()
                                }
                            }

                            override fun onError(error: DnsResolver.DnsException) {
                                try {
                                    if (completed.compareAndSet(false, true)) {
                                        val cause = error.cause
                                        if (cause is ErrnoException) {
                                            ctx.errnoCode(cause.errno)
                                        } else {
                                            ctx.errorCode(RCODE_SERVFAIL)
                                        }
                                    }
                                } catch (_: Throwable) {
                                } finally {
                                    latch.countDown()
                                }
                            }
                        }
                    )
                } catch (_: Throwable) {
                    if (completed.compareAndSet(false, true)) {
                        runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                    }
                    return
                }
                if (!latch.await(4, TimeUnit.SECONDS)) {
                    signal.cancel()
                    if (completed.compareAndSet(false, true)) {
                        runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                    }
                }
            }

            override fun lookup(ctx: ExchangeContext, network: String, domain: String) {
                val dn = currentUnderlyingNetwork
                    ?: connectivityManager?.let { findBestPhysicalNetwork(it) }
                if (dn == null) {
                    runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                    return
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    if (dnsExecutor.isShutdown) {
                        runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                        return
                    }
                    val completed = AtomicBoolean(false)
                    val latch = CountDownLatch(1)
                    val signal = CancellationSignal()
                    ctx.onCancel(Func {
                        signal.cancel()
                        completed.set(true)
                        latch.countDown()
                    })
                    val callback = object : DnsResolver.Callback<Collection<InetAddress>> {
                        override fun onAnswer(answer: Collection<InetAddress>, rcode: Int) {
                            try {
                                if (completed.compareAndSet(false, true)) {
                                    if (rcode == 0) {
                                        ctx.success(answer.mapNotNull { it.hostAddress }.joinToString("\n"))
                                    } else {
                                        ctx.errorCode(rcode)
                                    }
                                }
                            } catch (_: Throwable) {
                            } finally {
                                latch.countDown()
                            }
                        }

                        override fun onError(error: DnsResolver.DnsException) {
                            try {
                                if (completed.compareAndSet(false, true)) {
                                    val cause = error.cause
                                    if (cause is ErrnoException) {
                                        ctx.errnoCode(cause.errno)
                                    } else {
                                        ctx.errorCode(RCODE_SERVFAIL)
                                    }
                                }
                            } catch (_: Throwable) {
                            } finally {
                                latch.countDown()
                            }
                        }
                    }
                    val type = when {
                        network.endsWith("4") -> DnsResolver.TYPE_A
                        network.endsWith("6") -> DnsResolver.TYPE_AAAA
                        else -> null
                    }
                    try {
                        if (type != null) {
                            DnsResolver.getInstance().query(
                                dn, domain, type, DnsResolver.FLAG_NO_RETRY, dnsExecutor, signal, callback
                            )
                        } else {
                            DnsResolver.getInstance().query(
                                dn, domain, DnsResolver.FLAG_NO_RETRY, dnsExecutor, signal, callback
                            )
                        }
                    } catch (_: Throwable) {
                        if (completed.compareAndSet(false, true)) {
                            runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                        }
                        return
                    }
                    if (!latch.await(4, TimeUnit.SECONDS)) {
                        signal.cancel()
                        if (completed.compareAndSet(false, true)) {
                            runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                        }
                    }
                } else {
                    val answer = try {
                        dn.getAllByName(domain)
                    } catch (_: UnknownHostException) {
                        runCatching { ctx.errorCode(RCODE_NXDOMAIN) }
                        return
                    } catch (_: Throwable) {
                        runCatching { ctx.errorCode(RCODE_SERVFAIL) }
                        return
                    }
                    runCatching { ctx.success(answer.mapNotNull { it.hostAddress }.joinToString("\n")) }
                }
            }
        }

        override fun underNetworkExtension(): Boolean = false
        override fun includeAllNetworks(): Boolean = false
        override fun clearDNSCache() {}
        override fun readWIFIState(): WIFIState? = null
        override fun localDNSTransport(): LocalDNSTransport? = localDnsTransport
        override fun registerMyInterface(name: String?) {}
        override fun sendNotification(notification: LibboxNotification?) {}
        override fun cancelNotification(identifier: String?, typeId: Int) {}
        override fun startNeighborMonitor(listener: NeighborUpdateListener?) {}
        override fun closeNeighborMonitor(listener: NeighborUpdateListener?) {}
        override fun usePlatformBridge(): Boolean = false
        override fun createBridge(options: BridgeOptions?): BridgeSession? = null
        override fun usePlatformShell(): Boolean = false
        override fun checkPlatformShell() {}
        override fun lookupUser(username: String?): PlatformUser = PlatformUser()
        override fun lookupSFTPServer(): String = ""
        override fun openShellSession(
            user: PlatformUser?,
            command: String?,
            env: StringIterator?,
            dir: String?,
            rows: Int,
            cols: Int
        ): ShellSession {
            throw UnsupportedOperationException("Shell session not supported on Android")
        }
        override fun readSystemSSHHostKey(): String = ""
        override fun tailscaleHostname(): String = ""

        override fun findConnectionOwner(
            ipProtocol: Int,
            sourceAddress: String?,
            sourcePort: Int,
            destinationAddress: String?,
            destinationPort: Int
        ): ConnectionOwner {
            val owner = ConnectionOwner()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                try {
                    val cm = connectivityManager ?: return owner
                    val proto = when (ipProtocol) {
                        6 -> OsConstants.IPPROTO_TCP
                        17 -> OsConstants.IPPROTO_UDP
                        else -> ipProtocol
                    }
                    val src = InetSocketAddress(InetAddress.getByName(sourceAddress), sourcePort)
                    val dst = InetSocketAddress(InetAddress.getByName(destinationAddress), destinationPort)
                    val uid = cm.getConnectionOwnerUid(proto, src, dst)
                    if (uid >= 0) {
                        owner.userId = uid
                        val pkgs = packageManager.getPackagesForUid(uid)?.toList() ?: emptyList()
                        if (pkgs.isNotEmpty()) {
                            owner.setAndroidPackageNames(ListStringIterator(pkgs))
                            owner.processPath = pkgs.first()
                        }
                    }
                } catch (_: Throwable) {}
            }
            return owner
        }
    }

    private class ListStringIterator(private val items: List<String>) : StringIterator {
        private var idx = 0
        override fun hasNext(): Boolean = idx < items.size
        override fun len(): Int = items.size
        override fun next(): String = items[idx++]
    }
}
