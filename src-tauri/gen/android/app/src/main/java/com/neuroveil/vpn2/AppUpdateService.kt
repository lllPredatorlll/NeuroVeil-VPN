package com.neuroveil.vpn2

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.Socket
import java.net.URL
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/**
 * Foreground service that downloads NeuroVeil VPN APK updates reliably in the background:
 * - Holds PARTIAL_WAKE_LOCK + WifiLock so screen lock / Doze does not break the transfer
 * - Keeps MainActivity screen awake (FLAG_KEEP_SCREEN_ON) while actively downloading in foreground
 * - Supports HTTP Range resume (.part) + multi-attempt retry + local VPN SOCKS5 proxy fallback
 * - Reuses an already-downloaded verified APK for the same URL without re-downloading
 * - Posts a live progress notification and a high-priority tap-to-install notification on completion
 */
class AppUpdateService : Service() {

    data class UpdateSnapshot(
        val stage: String = "idle",
        val active: Boolean = false,
        val downloaded: Long = 0L,
        val total: Long = 0L,
        val percent: Double = 0.0,
        val speedBps: Long = 0L,
        val downloadUrl: String = "",
        val assetName: String = "",
        val version: String = "",
        val apkPath: String = "",
        val error: String = "",
        val installerLaunched: Boolean = false,
        val updatedAtMs: Long = 0L,
    )

    companion object {
        const val ACTION_START_DOWNLOAD = "com.neuroveil.vpn2.ACTION_START_UPDATE_DOWNLOAD"
        const val ACTION_CANCEL_DOWNLOAD = "com.neuroveil.vpn2.ACTION_CANCEL_UPDATE_DOWNLOAD"

        const val EXTRA_DOWNLOAD_URL = "download_url"
        const val EXTRA_ASSET_NAME = "asset_name"
        const val EXTRA_EXPECTED_SIZE = "expected_size"
        const val EXTRA_VERSION = "version"
        const val EXTRA_EXPECTED_SHA256 = "expected_sha256"

        const val EXTRA_TRIGGER_UPDATE_INSTALL = "com.neuroveil.vpn2.EXTRA_TRIGGER_UPDATE_INSTALL"
        const val EXTRA_APK_PATH = "com.neuroveil.vpn2.EXTRA_APK_PATH"

        private const val CHANNEL_PROGRESS_ID = "neuroveil_app_update_progress"
        private const val CHANNEL_READY_ID = "neuroveil_app_update_ready"
        private const val NOTIF_PROGRESS_ID = 2025
        private const val NOTIF_READY_ID = 2026

        private const val USER_AGENT = "NeuroVeilVPN-Updater/2.0"
        private const val MAX_REDIRECTS = 8
        private const val MAX_ATTEMPTS = 8
        private const val MIN_VALID_APK_BYTES = 1_000_000L
        private const val CONNECT_TIMEOUT_MS = 20_000
        private const val READ_TIMEOUT_MS = 30_000

        private val stateRef = AtomicReference(UpdateSnapshot())
        private val downloadExecutor = Executors.newSingleThreadExecutor()
        private val runGeneration = AtomicLong(0L)
        private val cancelRequested = AtomicBoolean(false)
        private val pendingAutoInstallConsumed = AtomicBoolean(false)

        fun getSnapshot(): UpdateSnapshot = stateRef.get()

        fun isDownloadActive(): Boolean = stateRef.get().active

        fun ensureNotificationChannels(context: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                runCatching {
                    val mgr = context.applicationContext.getSystemService(NotificationManager::class.java)
                        ?: return
                    if (mgr.getNotificationChannel(CHANNEL_PROGRESS_ID) == null) {
                        val ch = NotificationChannel(
                            CHANNEL_PROGRESS_ID,
                            "Загрузка обновлений NeuroVeil VPN",
                            NotificationManager.IMPORTANCE_LOW
                        ).apply {
                            description = "Прогресс фоновой загрузки обновления приложения"
                            setShowBadge(false)
                            setSound(null, null)
                            enableVibration(false)
                            enableLights(false)
                        }
                        mgr.createNotificationChannel(ch)
                    }
                    if (mgr.getNotificationChannel(CHANNEL_READY_ID) == null) {
                        val ch = NotificationChannel(
                            CHANNEL_READY_ID,
                            "Готовые обновления NeuroVeil VPN",
                            NotificationManager.IMPORTANCE_HIGH
                        ).apply {
                            description = "Уведомление о готовности скачанного обновления к установке"
                            setShowBadge(true)
                        }
                        mgr.createNotificationChannel(ch)
                    }
                }
            }
        }

        fun startDownload(
            context: Context,
            downloadUrl: String,
            assetName: String,
            expectedSize: Long,
            version: String,
            expectedSha256: String = "",
        ): UpdateSnapshot {
            val appCtx = context.applicationContext
            val cleanUrl = downloadUrl.trim()
            val cleanName = assetName.trim()
            val cleanVersion = version.trim()
            val cleanSha256 = expectedSha256.trim().lowercase(Locale.US)
            val officialPrefix = "https://github.com/lllPredatorlll/NeuroVeil-VPN/releases/download/"
            val validSha256 = cleanSha256.length == 64 && cleanSha256.all { it in '0'..'9' || it in 'a'..'f' }
            if (!cleanUrl.startsWith(officialPrefix) || !validSha256) {
                val errSnap = UpdateSnapshot(
                    stage = "error",
                    active = false,
                    downloaded = 0L,
                    total = expectedSize,
                    percent = 0.0,
                    speedBps = 0L,
                    downloadUrl = cleanUrl,
                    assetName = cleanName,
                    version = cleanVersion,
                    apkPath = "",
                    error = "Некорректный источник обновления или отсутствует контрольная сумма SHA-256.",
                    installerLaunched = false,
                    updatedAtMs = System.currentTimeMillis(),
                )
                stateRef.set(errSnap)
                return errSnap
            }

            ensureNotificationChannels(appCtx)

            val current = stateRef.get()
            // If already downloading the exact same URL, attach without resetting progress!
            if (current.active && current.downloadUrl == cleanUrl && cleanUrl.isNotEmpty()) {
                MainActivity.updateKeepScreenOn(true)
                return current
            }

            // Fast-path: check if a verified APK for this exact URL (+ SHA-256) is already cached on disk
            val cachedApk = findValidCachedApk(appCtx, cleanUrl, expectedSize, cleanSha256)
            if (cachedApk != null) {
                val size = cachedApk.length()
                pendingAutoInstallConsumed.set(false)
                val readySnap = UpdateSnapshot(
                    stage = "ready",
                    active = false,
                    downloaded = size,
                    total = maxOf(size, expectedSize),
                    percent = 100.0,
                    speedBps = 0L,
                    downloadUrl = cleanUrl,
                    assetName = cleanName,
                    version = cleanVersion,
                    apkPath = cachedApk.absolutePath,
                    error = "",
                    installerLaunched = false,
                    updatedAtMs = System.currentTimeMillis(),
                )
                stateRef.set(readySnap)
                MainActivity.updateKeepScreenOn(false)
                return readySnap
            }

            // Check if partial .part file exists for this URL so initial UI reflects resumed bytes
            val updatesDir = getUpdatesDir(appCtx)
            val partFile = File(updatesDir, "NeuroVeil-update.apk.part")
            val partMeta = File(updatesDir, "NeuroVeil-update.apk.part.meta")
            val resumedBytes = if (partFile.exists() && partMeta.exists() && runCatching { partMeta.readText().trim() == cleanUrl }.getOrDefault(false)) {
                partFile.length().coerceAtLeast(0L)
            } else {
                0L
            }
            val initialTotal = maxOf(expectedSize, resumedBytes)
            val initialPct = if (initialTotal > 0L) {
                (resumedBytes.toDouble() / initialTotal.toDouble() * 100.0).coerceIn(0.0, 99.9)
            } else {
                0.0
            }

            cancelRequested.set(false)
            pendingAutoInstallConsumed.set(false)
            val startingSnap = UpdateSnapshot(
                stage = "connecting",
                active = true,
                downloaded = resumedBytes,
                total = initialTotal,
                percent = initialPct,
                speedBps = 0L,
                downloadUrl = cleanUrl,
                assetName = cleanName,
                version = cleanVersion,
                apkPath = "",
                error = "",
                installerLaunched = false,
                updatedAtMs = System.currentTimeMillis(),
            )
            stateRef.set(startingSnap)
            MainActivity.updateKeepScreenOn(true)

            val intent = Intent(appCtx, AppUpdateService::class.java).apply {
                action = ACTION_START_DOWNLOAD
                putExtra(EXTRA_DOWNLOAD_URL, cleanUrl)
                putExtra(EXTRA_ASSET_NAME, cleanName)
                putExtra(EXTRA_EXPECTED_SIZE, expectedSize)
                putExtra(EXTRA_VERSION, cleanVersion)
                putExtra(EXTRA_EXPECTED_SHA256, cleanSha256)
            }
            ContextCompat.startForegroundService(appCtx, intent)
            return startingSnap
        }

        fun cancelDownload(context: Context) {
            cancelRequested.set(true)
            runGeneration.incrementAndGet()
            MainActivity.updateKeepScreenOn(false)
            val cur = stateRef.get()
            stateRef.set(
                cur.copy(
                    stage = "idle",
                    active = false,
                    speedBps = 0L,
                    error = "",
                    updatedAtMs = System.currentTimeMillis(),
                )
            )
            runCatching {
                val intent = Intent(context.applicationContext, AppUpdateService::class.java).apply {
                    action = ACTION_CANCEL_DOWNLOAD
                }
                context.applicationContext.startService(intent)
            }
        }

        fun cancelReadyNotification(context: Context) {
            runCatching {
                val mgr = context.applicationContext.getSystemService(NotificationManager::class.java)
                mgr?.cancel(NOTIF_READY_ID)
            }
        }

        fun markInstallerLaunched(apkPath: String, launched: Boolean) {
            val cur = stateRef.get()
            if (cur.apkPath == apkPath || cur.stage == "ready" || cur.stage == "installing") {
                pendingAutoInstallConsumed.set(launched)
                stateRef.set(
                    cur.copy(
                        stage = if (launched) "installing" else "ready",
                        active = false,
                        installerLaunched = launched,
                        updatedAtMs = System.currentTimeMillis(),
                    )
                )
            }
        }

        /**
         * Returns the ready APK path once when the app returns to foreground after
         * a background download completed while locked/minimized (or right after the user
         * granted "Install unknown apps" permission and returned from Settings).
         */
        fun consumeReadyApkForAutoInstall(context: Context): String? {
            val cur = stateRef.get()
            if (cur.stage != "ready" || cur.installerLaunched || cur.apkPath.isBlank()) {
                return null
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
                return null
            }
            val file = File(cur.apkPath)
            if (!isValidApkFile(file)) {
                return null
            }
            if (pendingAutoInstallConsumed.compareAndSet(false, true)) {
                return cur.apkPath
            }
            return null
        }

        fun getUpdatesDir(context: Context): File {
            val dir = File(context.applicationContext.cacheDir, "updates")
            if (!dir.exists()) {
                dir.mkdirs()
            }
            return dir
        }

        fun isValidApkFile(file: File): Boolean {
            if (!file.exists() || !file.isFile || file.length() < MIN_VALID_APK_BYTES) {
                return false
            }
            return runCatching {
                FileInputStream(file).use { fis ->
                    val magic = ByteArray(2)
                    val read = fis.read(magic)
                    read == 2 && magic[0] == 'P'.code.toByte() && magic[1] == 'K'.code.toByte()
                }
            }.getOrDefault(false)
        }

        fun computeFileSha256Hex(file: File): String? {
            return runCatching {
                val md = java.security.MessageDigest.getInstance("SHA-256")
                FileInputStream(file).use { fis ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = fis.read(buf)
                        if (n <= 0) break
                        md.update(buf, 0, n)
                    }
                }
                md.digest().joinToString("") { "%02x".format(it) }
            }.getOrNull()
        }

        private fun findValidCachedApk(
            context: Context,
            downloadUrl: String,
            expectedSize: Long,
            expectedSha256: String = "",
        ): File? {
            if (downloadUrl.isBlank()) return null
            val updatesDir = getUpdatesDir(context)
            val apkFile = File(updatesDir, "NeuroVeil-update.apk")
            val metaFile = File(updatesDir, "NeuroVeil-update.meta")
            if (!apkFile.exists() || !metaFile.exists()) return null
            val savedUrl = runCatching { metaFile.readLines().firstOrNull()?.trim().orEmpty() }.getOrDefault("")
            if (savedUrl != downloadUrl) return null
            if (expectedSize > 0L && apkFile.length() != expectedSize) return null
            if (!isValidApkFile(apkFile)) return null
            val cleanSha = expectedSha256.trim().lowercase(Locale.US)
            if (cleanSha.length != 64 || !cleanSha.all { it in '0'..'9' || it in 'a'..'f' }) {
                return null
            }
            val actualSha = computeFileSha256Hex(apkFile)
            if (actualSha == null || !actualSha.equals(cleanSha, ignoreCase = true)) {
                runCatching { apkFile.delete() }
                runCatching { metaFile.delete() }
                return null
            }
            return apkFile
        }

        /**
         * Shared APK installer helper used by VpnBridgePlugin, MainActivity, and AppUpdateService.
         * Returns Pair(status, message) where status is "installing", "permission_needed", or "error".
         */
        fun launchApkInstaller(context: Context, apkPath: String, activity: Activity? = null): Pair<String, String> {
            val trimmed = apkPath.trim()
            if (trimmed.isEmpty()) {
                return Pair("error", "Путь к APK-файлу пуст")
            }
            val apkFile = File(trimmed)
            val canonicalUpdatesDir = runCatching { getUpdatesDir(context).canonicalPath }.getOrNull()
            val canonicalApkPath = runCatching { apkFile.canonicalPath }.getOrNull()
            if (
                canonicalUpdatesDir.isNullOrBlank() ||
                canonicalApkPath.isNullOrBlank() ||
                !canonicalApkPath.startsWith(canonicalUpdatesDir + File.separator)
            ) {
                return Pair("error", "Недопустимый путь к APK-файлу обновления")
            }
            if (!isValidApkFile(apkFile)) {
                return Pair("error", "Скачанный APK-файл повреждён или не найден")
            }

            val ctx = activity ?: context.applicationContext

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !ctx.packageManager.canRequestPackageInstalls()) {
                return try {
                    val permIntent = Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${ctx.packageName}")
                    ).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    ctx.startActivity(permIntent)
                    markInstallerLaunched(trimmed, false)
                    Pair(
                        "permission_needed",
                        "Разрешите установку из этого источника в открывшихся настройках и нажмите «Установить обновление» ещё раз."
                    )
                } catch (e: Throwable) {
                    Pair("error", "Нужно разрешение на установку APK из неизвестных источников: ${e.message}")
                }
            }

            return try {
                cancelReadyNotification(ctx)
                // Gracefully stop active VPN before Android replaces the APK in-place so the OS
                // never SIGKILLs `:vpn` mid-tunnel leaving stale sockets/TUN state behind.
                if (android.os.Looper.myLooper() != android.os.Looper.getMainLooper()) {
                    runCatching { VpnStateProvider.stopBeforeUpdate(ctx) }
                } else {
                    runCatching {
                        val stopIntent = Intent(ctx.applicationContext, NeuroVeilVpnService::class.java).apply {
                            action = NeuroVeilVpnService.ACTION_STOP
                        }
                        ctx.applicationContext.startService(stopIntent)
                    }
                }
                val contentUri = FileProvider.getUriForFile(
                    ctx,
                    "${ctx.packageName}.fileprovider",
                    apkFile
                )
                val installIntent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(contentUri, "application/vnd.android.package-archive")
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                ctx.startActivity(installIntent)
                markInstallerLaunched(trimmed, true)
                Pair(
                    "installing",
                    "APK загружен. Подтвердите установку обновления в системном окне Android."
                )
            } catch (e: Throwable) {
                Pair("error", "Не удалось открыть установщик APK: ${e.message}")
            }
        }

        fun formatBytesShort(bytes: Long): String {
            if (bytes < 1024L) return "$bytes Б"
            val kb = bytes.toDouble() / 1024.0
            if (kb < 1024.0) return String.format(Locale.US, "%.0f КБ", kb)
            val mb = kb / 1024.0
            return String.format(Locale.US, "%.1f МБ", mb)
        }
    }

    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ensureNotificationChannels(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureNotificationChannels(this)

        val action = intent?.action
        if (action == ACTION_CANCEL_DOWNLOAD) {
            cancelRequested.set(true)
            releaseLocks()
            MainActivity.updateKeepScreenOn(false)
            runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
            stopSelf()
            return START_NOT_STICKY
        }

        val downloadUrl = intent?.getStringExtra(EXTRA_DOWNLOAD_URL)?.trim().orEmpty()
        val assetName = intent?.getStringExtra(EXTRA_ASSET_NAME)?.trim().orEmpty()
        val expectedSize = intent?.getLongExtra(EXTRA_EXPECTED_SIZE, 0L) ?: 0L
        val version = intent?.getStringExtra(EXTRA_VERSION)?.trim().orEmpty()
        val expectedSha256 = intent?.getStringExtra(EXTRA_EXPECTED_SHA256)?.trim().orEmpty()

        if (downloadUrl.isEmpty()) {
            // Satisfy Android 12+ foreground contract before stopping
            runCatching { startForegroundCompat(buildProgressNotification("Обновление NeuroVeil VPN", "Подготовка...", 0, true)) }
            releaseLocks()
            MainActivity.updateKeepScreenOn(false)
            runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
            stopSelf()
            return START_NOT_STICKY
        }

        val title = if (version.isNotEmpty()) "Обновление NeuroVeil v$version" else "Обновление NeuroVeil VPN"
        runCatching {
            startForegroundCompat(buildProgressNotification(title, "Подключение к серверу...", 0, true))
        }

        val myGen = runGeneration.incrementAndGet()
        cancelRequested.set(false)
        acquireLocks()
        MainActivity.updateKeepScreenOn(true)

        downloadExecutor.execute {
            runDownloadJob(myGen, downloadUrl, assetName, expectedSize, version, expectedSha256)
        }

        return START_NOT_STICKY
    }

    override fun onDestroy() {
        releaseLocks()
        MainActivity.updateKeepScreenOn(false)
        super.onDestroy()
    }

    private fun startForegroundCompat(notification: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIF_PROGRESS_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(NOTIF_PROGRESS_ID, notification)
        }
    }

    private fun updateProgressNotification(title: String, text: String, percent: Int, indeterminate: Boolean) {
        runCatching {
            val mgr = getSystemService(NotificationManager::class.java) ?: return
            mgr.notify(NOTIF_PROGRESS_ID, buildProgressNotification(title, text, percent, indeterminate))
        }
    }

    private fun buildProgressNotification(
        title: String,
        text: String,
        percent: Int,
        indeterminate: Boolean,
    ): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        val contentPending = PendingIntent.getActivity(this, 2025, openIntent, piFlags)

        return NotificationCompat.Builder(this, CHANNEL_PROGRESS_ID)
            .setSmallIcon(R.drawable.ic_qs_tile)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(contentPending)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setProgress(100, percent.coerceIn(0, 100), indeterminate)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .build()
    }

    private fun postReadyToInstallNotification(version: String, apkPath: String) {
        runCatching {
            val mgr = getSystemService(NotificationManager::class.java) ?: return
            val installOpenIntent = Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                putExtra(EXTRA_TRIGGER_UPDATE_INSTALL, true)
                putExtra(EXTRA_APK_PATH, apkPath)
            }
            val piFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val pending = PendingIntent.getActivity(this, 2026, installOpenIntent, piFlags)

            val title = if (version.isNotEmpty()) {
                "Обновление NeuroVeil v$version готово"
            } else {
                "Обновление NeuroVeil VPN готово"
            }
            val notif = NotificationCompat.Builder(this, CHANNEL_READY_ID)
                .setSmallIcon(R.drawable.ic_qs_tile)
                .setContentTitle(title)
                .setContentText("Нажмите, чтобы установить обновление")
                .setContentIntent(pending)
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setCategory(NotificationCompat.CATEGORY_STATUS)
                .build()
            mgr.notify(NOTIF_READY_ID, notif)
        }
    }

    private fun acquireLocks() {
        runCatching {
            val pm = getSystemService(PowerManager::class.java)
            if (pm != null && wakeLock == null) {
                val wl = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "NeuroVeil:AppUpdateWakeLock")
                wl.setReferenceCounted(false)
                // Safety timeout: 20 minutes
                wl.acquire(20L * 60L * 1000L)
                wakeLock = wl
            }
        }
        runCatching {
            val wm = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            if (wm != null && wifiLock == null) {
                val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    WifiManager.WIFI_MODE_FULL_LOW_LATENCY
                } else {
                    @Suppress("DEPRECATION")
                    WifiManager.WIFI_MODE_FULL_HIGH_PERF
                }
                val lock = wm.createWifiLock(mode, "NeuroVeil:AppUpdateWifiLock")
                lock.setReferenceCounted(false)
                lock.acquire()
                wifiLock = lock
            }
        }
    }

    private fun releaseLocks() {
        runCatching {
            wakeLock?.let { if (it.isHeld) it.release() }
        }
        wakeLock = null
        runCatching {
            wifiLock?.let { if (it.isHeld) it.release() }
        }
        wifiLock = null
    }

    private fun isStillCurrent(gen: Long): Boolean {
        return !cancelRequested.get() && runGeneration.get() == gen
    }

    private fun detectLocalSocksPort(): Int? {
        val ports = intArrayOf(2081, 2082, 2083, 2084, 2080)
        for (port in ports) {
            val reachable = runCatching {
                Socket().use { s ->
                    s.connect(InetSocketAddress("127.0.0.1", port), 180)
                    true
                }
            }.getOrDefault(false)
            if (reachable) return port
        }
        return null
    }

    private fun openConnectionWithRedirects(
        startUrl: String,
        rangeStart: Long,
        socksPort: Int?,
    ): HttpURLConnection {
        var currentUrl = startUrl
        val proxy = if (socksPort != null) {
            Proxy(Proxy.Type.SOCKS, InetSocketAddress("127.0.0.1", socksPort))
        } else {
            Proxy.NO_PROXY
        }

        for (hop in 0..MAX_REDIRECTS) {
            val urlObj = URL(currentUrl)
            if (!urlObj.protocol.equals("https", ignoreCase = true)) {
                throw IllegalStateException("Загрузка обновления разрешена только по HTTPS")
            }
            val conn = (urlObj.openConnection(proxy) as HttpURLConnection).apply {
                instanceFollowRedirects = false
                connectTimeout = CONNECT_TIMEOUT_MS
                readTimeout = READ_TIMEOUT_MS
                requestMethod = "GET"
                setRequestProperty("User-Agent", USER_AGENT)
                setRequestProperty("Accept", "*/*")
                setRequestProperty("Accept-Encoding", "identity")
                if (rangeStart > 0L) {
                    setRequestProperty("Range", "bytes=$rangeStart-")
                }
            }
            conn.connect()
            val code = conn.responseCode
            if (code in setOf(301, 302, 303, 307, 308)) {
                val location = conn.getHeaderField("Location")
                conn.disconnect()
                if (location.isNullOrBlank()) {
                    throw IllegalStateException("Пустой редирект (HTTP $code)")
                }
                currentUrl = URL(urlObj, location).toString()
                continue
            }
            return conn
        }
        throw IllegalStateException("Слишком много перенаправлений при скачивании APK")
    }

    private fun parseTotalFromContentRange(header: String?): Long {
        if (header.isNullOrBlank()) return 0L
        // Format: "bytes 12345-67890/99999"
        val slashIdx = header.lastIndexOf('/')
        if (slashIdx < 0 || slashIdx + 1 >= header.length) return 0L
        val totalPart = header.substring(slashIdx + 1).trim()
        return totalPart.toLongOrNull() ?: 0L
    }

    private fun runDownloadJob(
        gen: Long,
        downloadUrl: String,
        assetName: String,
        expectedSize: Long,
        version: String,
        expectedSha256: String,
    ) {
        val title = if (version.isNotEmpty()) "Обновление NeuroVeil v$version" else "Обновление NeuroVeil VPN"
        val updatesDir = getUpdatesDir(this)
        val apkFile = File(updatesDir, "NeuroVeil-update.apk")
        val metaFile = File(updatesDir, "NeuroVeil-update.meta")
        val partFile = File(updatesDir, "NeuroVeil-update.apk.part")
        val partMeta = File(updatesDir, "NeuroVeil-update.apk.part.meta")

        try {
            // Double-check cache hit in worker thread
            val cached = findValidCachedApk(this, downloadUrl, expectedSize, expectedSha256)
            if (cached != null) {
                finishDownloadSuccess(cached, downloadUrl, assetName, expectedSize, version)
                return
            }

            // Prepare/validate existing .part file for HTTP Range resume
            val samePartUrl = partFile.exists() && partMeta.exists() && runCatching {
                partMeta.readText().trim() == downloadUrl
            }.getOrDefault(false)
            if (!samePartUrl) {
                runCatching { partFile.delete() }
                runCatching { partMeta.writeText(downloadUrl) }
            }

            var lastErrorMsg = "Не удалось скачать APK"
            var downloadComplete = false
            var knownTotal = expectedSize

            for (attempt in 1..MAX_ATTEMPTS) {
                if (!isStillCurrent(gen)) return

                val existingBytes = if (partFile.exists()) partFile.length().coerceAtLeast(0L) else 0L
                val useSocksPort: Int? = if (attempt % 2 == 0) detectLocalSocksPort() else null
                var conn: HttpURLConnection? = null

                try {
                    val resumePct = if (knownTotal > 0L) {
                        (existingBytes.toDouble() / knownTotal.toDouble() * 100.0).coerceIn(0.0, 99.9)
                    } else {
                        0.0
                    }
                    stateRef.set(
                        UpdateSnapshot(
                            stage = if (existingBytes > 0L) "downloading" else "connecting",
                            active = true,
                            downloaded = existingBytes,
                            total = maxOf(knownTotal, existingBytes),
                            percent = resumePct,
                            speedBps = 0L,
                            downloadUrl = downloadUrl,
                            assetName = assetName,
                            version = version,
                            apkPath = "",
                            error = "",
                            installerLaunched = false,
                            updatedAtMs = System.currentTimeMillis(),
                        )
                    )
                    updateProgressNotification(
                        title,
                        if (existingBytes > 0L) {
                            "Возобновление: ${resumePct.toInt()}% (${formatBytesShort(existingBytes)})"
                        } else {
                            "Подключение к серверу..."
                        },
                        resumePct.toInt(),
                        knownTotal <= 0L && existingBytes <= 0L,
                    )

                    conn = openConnectionWithRedirects(downloadUrl, existingBytes, useSocksPort)
                    val code = conn.responseCode

                    if (code == 416) {
                        // Range not satisfiable: maybe file is already complete!
                        conn.disconnect()
                        conn = null
                        if (isValidApkFile(partFile) && (expectedSize <= 0L || partFile.length() == expectedSize)) {
                            downloadComplete = true
                            break
                        }
                        // Stale/corrupt partial file — restart cleanly from 0
                        runCatching { partFile.delete() }
                        lastErrorMsg = "HTTP 416 — перезапуск загрузки с начала"
                        continue
                    }

                    if (code != HttpURLConnection.HTTP_OK && code != HttpURLConnection.HTTP_PARTIAL) {
                        conn.disconnect()
                        conn = null
                        lastErrorMsg = "Сервер вернул HTTP $code"
                        throw IllegalStateException(lastErrorMsg)
                    }

                    val appendMode = (code == HttpURLConnection.HTTP_PARTIAL && existingBytes > 0L)
                    var downloaded = if (appendMode) existingBytes else 0L
                    val contentLength = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                        conn.contentLengthLong
                    } else {
                        conn.contentLength.toLong()
                    }
                    val rangeTotal = parseTotalFromContentRange(conn.getHeaderField("Content-Range"))
                    val attemptTotal = when {
                        rangeTotal > 0L -> rangeTotal
                        contentLength > 0L && appendMode -> existingBytes + contentLength
                        contentLength > 0L -> contentLength
                        else -> knownTotal
                    }
                    if (attemptTotal > 0L) {
                        knownTotal = attemptTotal
                    }

                    val sessionStartMs = System.currentTimeMillis()
                    var sessionBytes = 0L
                    var lastStateEmitMs = 0L
                    var lastNotifMs = 0L

                    conn.inputStream.use { input ->
                        FileOutputStream(partFile, appendMode).use { output ->
                            val buf = ByteArray(32 * 1024)
                            while (true) {
                                if (!isStillCurrent(gen)) {
                                    return
                                }
                                val read = input.read(buf)
                                if (read == -1) break
                                if (read == 0) continue

                                output.write(buf, 0, read)
                                downloaded += read.toLong()
                                sessionBytes += read.toLong()

                                val now = System.currentTimeMillis()
                                if (now - lastStateEmitMs >= 150L) {
                                    lastStateEmitMs = now
                                    val elapsedSec = ((now - sessionStartMs).coerceAtLeast(100L)) / 1000.0
                                    val speedBps = (sessionBytes.toDouble() / elapsedSec).toLong().coerceAtLeast(0L)
                                    val effectiveTotal = maxOf(knownTotal, downloaded)
                                    val pct = if (effectiveTotal > 0L) {
                                        (downloaded.toDouble() / effectiveTotal.toDouble() * 100.0).coerceIn(0.0, 99.9)
                                    } else {
                                        0.0
                                    }
                                    stateRef.set(
                                        UpdateSnapshot(
                                            stage = "downloading",
                                            active = true,
                                            downloaded = downloaded,
                                            total = effectiveTotal,
                                            percent = pct,
                                            speedBps = speedBps,
                                            downloadUrl = downloadUrl,
                                            assetName = assetName,
                                            version = version,
                                            apkPath = "",
                                            error = "",
                                            installerLaunched = false,
                                            updatedAtMs = now,
                                        )
                                    )
                                    if (now - lastNotifMs >= 650L) {
                                        lastNotifMs = now
                                        val speedStr = if (speedBps > 0L) " • ${formatBytesShort(speedBps)}/с" else ""
                                        val sizeStr = if (effectiveTotal > 0L) {
                                            "${formatBytesShort(downloaded)} / ${formatBytesShort(effectiveTotal)}"
                                        } else {
                                            formatBytesShort(downloaded)
                                        }
                                        updateProgressNotification(
                                            title,
                                            "${pct.toInt()}% ($sizeStr$speedStr)",
                                            pct.toInt(),
                                            effectiveTotal <= 0L,
                                        )
                                    }
                                }
                            }
                            output.flush()
                        }
                    }

                    conn.disconnect()
                    conn = null

                    if (knownTotal > 0L && downloaded < knownTotal) {
                        lastErrorMsg = "Соединение прервалось (${formatBytesShort(downloaded)} из ${formatBytesShort(knownTotal)})"
                        throw IllegalStateException(lastErrorMsg)
                    }
                    if (downloaded < MIN_VALID_APK_BYTES) {
                        lastErrorMsg = "Загруженный файл слишком мал ($downloaded байт)"
                        runCatching { partFile.delete() }
                        throw IllegalStateException(lastErrorMsg)
                    }

                    downloadComplete = true
                    break
                } catch (e: Throwable) {
                    runCatching { conn?.disconnect() }
                    if (!isStillCurrent(gen)) return
                    lastErrorMsg = e.message?.takeIf { it.isNotBlank() } ?: e.javaClass.simpleName
                    if (attempt < MAX_ATTEMPTS) {
                        val backoffMs = (attempt * 1500L).coerceAtMost(8000L)
                        val curDownloaded = if (partFile.exists()) partFile.length().coerceAtLeast(0L) else 0L
                        val curPct = if (knownTotal > 0L) {
                            (curDownloaded.toDouble() / knownTotal.toDouble() * 100.0).coerceIn(0.0, 99.9)
                        } else {
                            0.0
                        }
                        updateProgressNotification(
                            title,
                            "Переподключение ($attempt/$MAX_ATTEMPTS)... ${curPct.toInt()}%",
                            curPct.toInt(),
                            knownTotal <= 0L,
                        )
                        try {
                            Thread.sleep(backoffMs)
                        } catch (_: InterruptedException) {
                            if (!isStillCurrent(gen)) return
                        }
                    }
                }
            }

            if (!isStillCurrent(gen)) return

            if (!downloadComplete) {
                failDownload(lastErrorMsg, downloadUrl, assetName, version)
                return
            }

            // Stage: verifying APK integrity
            val finalSize = partFile.length()
            val totalForVerify = maxOf(knownTotal, finalSize)
            stateRef.set(
                UpdateSnapshot(
                    stage = "verifying",
                    active = true,
                    downloaded = finalSize,
                    total = totalForVerify,
                    percent = 100.0,
                    speedBps = 0L,
                    downloadUrl = downloadUrl,
                    assetName = assetName,
                    version = version,
                    apkPath = "",
                    error = "",
                    installerLaunched = false,
                    updatedAtMs = System.currentTimeMillis(),
                )
            )
            updateProgressNotification(title, "Проверка целостности APK...", 100, true)

            if (!isValidApkFile(partFile)) {
                runCatching { partFile.delete() }
                runCatching { partMeta.delete() }
                failDownload("Скачанный файл не является корректным APK.", downloadUrl, assetName, version)
                return
            }

            val cleanExpectedSha = expectedSha256.trim().lowercase(Locale.US)
            if (cleanExpectedSha.length != 64 || !cleanExpectedSha.all { it in '0'..'9' || it in 'a'..'f' }) {
                runCatching { partFile.delete() }
                runCatching { partMeta.delete() }
                failDownload(
                    "Отсутствует корректная контрольная сумма SHA-256 релиза. Установка APK отменена.",
                    downloadUrl,
                    assetName,
                    version,
                )
                return
            }
            val actualSha = computeFileSha256Hex(partFile)
            if (actualSha == null || !actualSha.equals(cleanExpectedSha, ignoreCase = true)) {
                runCatching { partFile.delete() }
                runCatching { partMeta.delete() }
                failDownload(
                    "Контрольная сумма SHA-256 APK не совпала. Установка отменена из соображений безопасности.",
                    downloadUrl,
                    assetName,
                    version,
                )
                return
            }

            runCatching { apkFile.delete() }
            val renamed = partFile.renameTo(apkFile)
            if (!renamed) {
                partFile.copyTo(apkFile, overwrite = true)
                runCatching { partFile.delete() }
            }
            runCatching { partMeta.delete() }
            runCatching {
                metaFile.writeText("$downloadUrl\n$version\n$assetName\n${apkFile.length()}")
            }

            finishDownloadSuccess(apkFile, downloadUrl, assetName, maxOf(totalForVerify, apkFile.length()), version)
        } catch (e: Throwable) {
            if (isStillCurrent(gen)) {
                failDownload(e.message ?: "Ошибка фоновой загрузки обновления", downloadUrl, assetName, version)
            }
        } finally {
            if (runGeneration.get() == gen || cancelRequested.get()) {
                releaseLocks()
                MainActivity.updateKeepScreenOn(false)
                runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
                stopSelf()
            }
        }
    }

    private fun finishDownloadSuccess(
        apkFile: File,
        downloadUrl: String,
        assetName: String,
        totalBytes: Long,
        version: String,
    ) {
        val apkPath = apkFile.absolutePath
        pendingAutoInstallConsumed.set(false)
        stateRef.set(
            UpdateSnapshot(
                stage = "ready",
                active = false,
                downloaded = apkFile.length(),
                total = maxOf(totalBytes, apkFile.length()),
                percent = 100.0,
                speedBps = 0L,
                downloadUrl = downloadUrl,
                assetName = assetName,
                version = version,
                apkPath = apkPath,
                error = "",
                installerLaunched = false,
                updatedAtMs = System.currentTimeMillis(),
            )
        )
        releaseLocks()
        MainActivity.updateKeepScreenOn(false)
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }

        val pm = getSystemService(PowerManager::class.java)
        val screenInteractive = pm?.isInteractive ?: true

        if (MainActivity.isActivityInForeground && screenInteractive) {
            // App is visible on unlocked screen: cleanly stop any active VPN on this worker thread
            // before opening the Android package installer so `:vpn` is never SIGKILLed mid-tunnel.
            runCatching { VpnStateProvider.stopBeforeUpdate(applicationContext) }
            if (pendingAutoInstallConsumed.compareAndSet(false, true)) {
                val (status, _) = MainActivity.launchPendingInstallerOnUiThread(apkPath)
                if (status != "installing") {
                    // Permission needed or fallback — also post notification so user can tap anytime
                    postReadyToInstallNotification(version, apkPath)
                }
            }
        } else {
            // Screen is locked or app is in background: notify user so 1 tap installs immediately
            postReadyToInstallNotification(version, apkPath)
        }
    }

    private fun failDownload(
        message: String,
        downloadUrl: String,
        assetName: String,
        version: String,
    ) {
        val prev = stateRef.get()
        stateRef.set(
            prev.copy(
                stage = "error",
                active = false,
                speedBps = 0L,
                downloadUrl = downloadUrl,
                assetName = assetName,
                version = version,
                error = message,
                updatedAtMs = System.currentTimeMillis(),
            )
        )
    }
}
