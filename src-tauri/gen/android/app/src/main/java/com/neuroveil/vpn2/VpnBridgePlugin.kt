package com.neuroveil.vpn2

import android.app.Activity
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.graphics.drawable.Icon
import android.net.Uri
import android.net.VpnService
import android.os.Build
import android.os.PowerManager
import android.provider.OpenableColumns
import android.provider.Settings
import android.util.Base64
import androidx.activity.result.ActivityResult
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.Executors

@InvokeArg
class StartVpnArgs {
    var configJson: String = ""
    var profileName: String = "NeuroVeil VPN"
    var profileId: String = ""
    var protocol: String = ""
}

@InvokeArg
class PickFileArgs {
    var mimeTypes: Array<String>? = null
}

@InvokeArg
class SaveFileArgs {
    var filename: String = "export.json"
    var mimeType: String = "application/octet-stream"
    var contentBase64: String = ""
}

@InvokeArg
class OpenUrlArgs {
    var url: String = ""
}

@InvokeArg
class InstallApkArgs {
    var apkPath: String = ""
}

@InvokeArg
class StartBackgroundUpdateArgs {
    var downloadUrl: String = ""
    var assetName: String = ""
    var expectedSize: Long = 0L
    var version: String = ""
    var expectedSha256: String = ""
}

@TauriPlugin
class VpnBridgePlugin(private val activity: Activity) : Plugin(activity) {

    private val bgExecutor = Executors.newCachedThreadPool()

    @Volatile private var pendingConfigJson: String? = null
    @Volatile private var pendingProfileName: String = "NeuroVeil VPN"
    @Volatile private var pendingProfileId: String = ""
    @Volatile private var pendingProtocol: String = ""
    @Volatile private var pendingSaveBytes: ByteArray? = null
    @Volatile private var pendingSaveFilename: String = "export.json"

    @Command
    fun startVpn(invoke: Invoke) {
        val args = invoke.parseArgs(StartVpnArgs::class.java)
        val cfg = args.configJson
        val name = args.profileName.ifBlank { "NeuroVeil VPN" }
        val profileId = args.profileId.trim()
        val protocol = args.protocol.trim()

        if (cfg.isBlank()) {
            invoke.reject("Пустая конфигурация sing-box")
            return
        }

        val prepareIntent = VpnService.prepare(activity)
        if (prepareIntent != null) {
            pendingConfigJson = cfg
            pendingProfileName = name
            pendingProfileId = profileId
            pendingProtocol = protocol
            startActivityForResult(invoke, prepareIntent, "onVpnPermissionResult")
            return
        }

        launchVpnServiceAndAwait(invoke, cfg, name, profileId, protocol)
    }

    @ActivityCallback
    fun onVpnPermissionResult(invoke: Invoke, result: ActivityResult) {
        val cfg = pendingConfigJson
        val name = pendingProfileName
        val pid = pendingProfileId
        val proto = pendingProtocol
        pendingConfigJson = null

        if (result.resultCode != Activity.RESULT_OK || cfg.isNullOrBlank()) {
            invoke.reject("Пользователь не выдал разрешение на создание VPN-подключения")
            return
        }
        launchVpnServiceAndAwait(invoke, cfg, name, pid, proto)
    }

    private fun launchVpnServiceAndAwait(
        invoke: Invoke,
        configJson: String,
        profileName: String,
        profileId: String,
        protocol: String
    ) {
        val appCtx = activity.applicationContext
        bgExecutor.execute {
            NeuroVeilVpnService.persistLastError(appCtx, null)
            val prepared = VpnStateProvider.prepareStart(appCtx, configJson, profileName, profileId, protocol)
            val intent = Intent(appCtx, NeuroVeilVpnService::class.java).apply {
                action = NeuroVeilVpnService.ACTION_START
                putExtra(NeuroVeilVpnService.EXTRA_CONFIG_JSON, configJson)
                putExtra(NeuroVeilVpnService.EXTRA_PROFILE_NAME, profileName)
                putExtra(NeuroVeilVpnService.EXTRA_PROFILE_ID, profileId)
                putExtra(NeuroVeilVpnService.EXTRA_PROTOCOL, protocol)
                putExtra(NeuroVeilVpnService.EXTRA_FROM_TILE, false)
            }
            val startTriggeredAt = System.currentTimeMillis()
            try {
                ContextCompat.startForegroundService(activity, intent)
            } catch (e: Throwable) {
                VpnStateProvider.stopAndWait(appCtx)
                invoke.reject("Не удалось запустить VPN-сервис: ${e.message}")
                return@execute
            }

            // Briefly await immediate startup failure or instant connection (~1400ms max)
            // so cold-starting `:vpn` (especially after an APK update) has time to enter onStartCommand.
            val deadline = startTriggeredAt + 1400L
            while (System.currentTimeMillis() < deadline) {
                val snap = VpnStateProvider.queryStatus(appCtx, drainLogs = false)
                val err = snap.lastError?.takeIf { it.isNotBlank() }
                    ?: NeuroVeilVpnService.readPersistedLastError(appCtx)
                if (!err.isNullOrBlank()) {
                    invoke.reject(err)
                    return@execute
                }
                if (snap.connected && !snap.connecting) {
                    invoke.resolve(JSObject().apply {
                        put("ok", true)
                        put("connected", true)
                        put("connecting", false)
                        put("tunnelRxConfirmed", snap.tunnelRxConfirmed)
                        put("socksPort", snap.socksPort)
                        put("localGwPort", snap.localGwPort)
                    })
                    return@execute
                }
                val elapsed = System.currentTimeMillis() - startTriggeredAt
                // If `:vpn` is still cold-starting (IPC failed or prepareStart didn't land yet),
                // keep waiting up to 1000ms for onStartCommand() instead of aborting after 60ms.
                if (!snap.connecting && !snap.connected && ((prepared && !snap.ipcFailed) || elapsed >= 1000L)) {
                    try {
                        Thread.sleep(90L)
                    } catch (_: InterruptedException) {}
                    val recheck = VpnStateProvider.queryStatus(appCtx, drainLogs = false)
                    if (recheck.connected && !recheck.connecting) {
                        invoke.resolve(JSObject().apply {
                            put("ok", true)
                            put("connected", true)
                            put("connecting", false)
                            put("tunnelRxConfirmed", recheck.tunnelRxConfirmed)
                            put("socksPort", recheck.socksPort)
                            put("localGwPort", recheck.localGwPort)
                        })
                        return@execute
                    }
                    if (!recheck.connecting) {
                        val detailedErr = recheck.lastError?.takeIf { it.isNotBlank() }
                            ?: NeuroVeilVpnService.readPersistedLastError(appCtx)
                            ?: if (recheck.ipcFailed) {
                                "Нет ответа от VPN-службы (:vpn IPC: ${recheck.ipcError ?: "timeout"})"
                            } else {
                                "Не удалось запустить VPN-туннель (служба остановилась)"
                            }
                        invoke.reject(detailedErr)
                        return@execute
                    }
                }
                try {
                    Thread.sleep(50L)
                } catch (_: InterruptedException) {
                    break
                }
            }
            val finalSnap = VpnStateProvider.queryStatus(appCtx, drainLogs = false)
            val finalErr = finalSnap.lastError?.takeIf { it.isNotBlank() }
                ?: NeuroVeilVpnService.readPersistedLastError(appCtx)
            if (!finalErr.isNullOrBlank()) {
                invoke.reject(finalErr)
            } else if (!finalSnap.connected && !finalSnap.connecting) {
                if (finalSnap.ipcFailed) {
                    invoke.reject("Нет ответа от VPN-службы (:vpn IPC: ${finalSnap.ipcError ?: "timeout"})")
                } else {
                    invoke.reject("Не удалось запустить VPN-туннель (служба остановилась)")
                }
            } else {
                invoke.resolve(JSObject().apply {
                    put("ok", true)
                    put("connected", finalSnap.connected && !finalSnap.connecting)
                    put("connecting", finalSnap.connecting)
                    put("tunnelRxConfirmed", finalSnap.tunnelRxConfirmed)
                    put("socksPort", finalSnap.socksPort)
                    put("localGwPort", finalSnap.localGwPort)
                })
            }
        }
    }

    @Command
    fun stopVpn(invoke: Invoke) {
        val appCtx = activity.applicationContext
        bgExecutor.execute {
            VpnStateProvider.stopAndWait(appCtx)
            invoke.resolve(JSObject().apply { put("ok", true) })
        }
    }

    @Command
    fun getVpnStatus(invoke: Invoke) {
        val appCtx = activity.applicationContext
        bgExecutor.execute {
            val snap = VpnStateProvider.queryStatus(appCtx, drainLogs = true)
            val logsArr = JSArray()
            for (line in snap.logs) {
                logsArr.put(line)
            }
            val obj = JSObject().apply {
                put("connected", snap.connected)
                put("connecting", snap.connecting)
                put("tunnelRxConfirmed", snap.tunnelRxConfirmed)
                put("socksPort", snap.socksPort)
                put("localGwPort", snap.localGwPort)
                put("upBytes", snap.upBytes)
                put("downBytes", snap.downBytes)
                put("upSpeed", snap.upSpeed)
                put("downSpeed", snap.downSpeed)
                put("logs", logsArr)
                put("libboxVersion", snap.libboxVersion)
                put("lastError", snap.lastError)
                putStringOrNull(this, "profileId", snap.profileId)
                put("profileName", snap.profileName)
                putStringOrNull(this, "protocol", snap.protocol)
                putStringOrNull(this, "veilTransportInfo", snap.veilTransportInfo)
                put("ipcFailed", snap.ipcFailed)
            }
            invoke.resolve(obj)
        }
    }

    private fun putStringOrNull(obj: JSObject, key: String, value: String?) {
        if (value == null) obj.put(key, null as String?) else obj.put(key, value)
    }

    @Command
    fun isBatteryOptimizationIgnored(invoke: Invoke) {
        val ignored = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            runCatching {
                val pm = activity.getSystemService(PowerManager::class.java)
                pm?.isIgnoringBatteryOptimizations(activity.packageName) ?: true
            }.getOrDefault(true)
        } else {
            true
        }
        invoke.resolve(JSObject().apply { put("ignored", ignored) })
    }

    @Command
    fun requestBatteryOptimizationExemption(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) {
            invoke.resolve(JSObject().apply {
                put("ignored", true)
                put("requested", false)
                put("message", "На данной версии Android ограничения фона не требуются.")
            })
            return
        }
        val pm = activity.getSystemService(PowerManager::class.java)
        val already = runCatching { pm?.isIgnoringBatteryOptimizations(activity.packageName) ?: false }.getOrDefault(false)
        if (already) {
            invoke.resolve(JSObject().apply {
                put("ignored", true)
                put("requested", false)
                put("message", "Фоновая работа без ограничений уже разрешена.")
            })
            return
        }
        try {
            val intent = Intent(
                Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                Uri.parse("package:${activity.packageName}")
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(intent)
            invoke.resolve(JSObject().apply {
                put("ignored", false)
                put("requested", true)
                put("message", "Подтвердите «Без ограничений» в системном диалоге Android, чтобы VPN не выключался в фоне.")
            })
        } catch (_: Throwable) {
            try {
                val fallback = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                activity.startActivity(fallback)
                invoke.resolve(JSObject().apply {
                    put("ignored", false)
                    put("requested", true)
                    put("message", "Найдите NeuroVeil VPN в списке и выберите «Не ограничивать» / «Без ограничений».")
                })
            } catch (e: Throwable) {
                invoke.reject("Не удалось открыть настройки оптимизации батареи: ${e.message}")
            }
        }
    }

    @Command
    fun requestAddQuickTile(invoke: Invoke) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            try {
                val sbm = activity.getSystemService(StatusBarManager::class.java)
                if (sbm == null) {
                    invoke.resolve(JSObject().apply {
                        put("status", "manual")
                        put("message", "Откройте шторку быстрых настроек и добавьте плитку «NeuroVeil VPN» вручную.")
                    })
                    return
                }
                val component = ComponentName(activity.applicationContext, NeuroVeilTileService::class.java)
                val icon = Icon.createWithResource(activity, R.drawable.ic_qs_tile)
                val resolved = java.util.concurrent.atomic.AtomicBoolean(false)
                sbm.requestAddTileService(
                    component,
                    "NeuroVeil VPN",
                    icon,
                    ContextCompat.getMainExecutor(activity)
                ) { resultCode ->
                    if (!resolved.compareAndSet(false, true)) return@requestAddTileService
                    val (st, msg) = when (resultCode) {
                        StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED ->
                            "added" to "Значок «NeuroVeil VPN» добавлен в верхнюю панель быстрых настроек."
                        StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED ->
                            "already_added" to "Значок «NeuroVeil VPN» уже находится в верхней панели."
                        StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_NOT_ADDED ->
                            "cancelled" to "Добавление значка отменено."
                        else ->
                            "manual" to "Добавьте плитку «NeuroVeil VPN» через кнопку редактирования (карандаш) в верхней шторке."
                    }
                    runCatching {
                        invoke.resolve(JSObject().apply {
                            put("status", st)
                            put("message", msg)
                        })
                    }
                }
            } catch (_: Throwable) {
                runCatching {
                    invoke.resolve(JSObject().apply {
                        put("status", "manual")
                        put("message", "Добавьте плитку «NeuroVeil VPN» через кнопку редактирования в шторке быстрых настроек.")
                    })
                }
            }
        } else {
            invoke.resolve(JSObject().apply {
                put("status", "manual")
                put("message", "На этой версии Android откройте верхнюю шторку -> карандаш (Изменить) -> перетащите «NeuroVeil VPN» вверх.")
            })
        }
    }

    @Command
    fun syncTileProfile(invoke: Invoke) {
        val args = invoke.parseArgs(StartVpnArgs::class.java)
        val cfg = args.configJson
        val name = args.profileName.ifBlank { "NeuroVeil VPN" }
        val profileId = args.profileId.trim()
        val protocol = args.protocol.trim()
        val appCtx = activity.applicationContext

        bgExecutor.execute {
            VpnStateProvider.syncTileProfile(appCtx, cfg, name, profileId, protocol)
            invoke.resolve(JSObject().apply { put("ok", true) })
        }
    }

    @Command
    fun clearLogs(invoke: Invoke) {
        val appCtx = activity.applicationContext
        bgExecutor.execute {
            VpnStateProvider.clearLogs(appCtx)
            invoke.resolve(JSObject())
        }
    }

    @Command
    fun getInstalledApps(invoke: Invoke) {
        bgExecutor.execute {
            try {
                val pm = activity.packageManager
                val selfPkg = activity.packageName
                val installed = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    pm.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0L))
                } else {
                    @Suppress("DEPRECATION")
                    pm.getInstalledApplications(PackageManager.GET_META_DATA)
                }

                data class AppItem(val name: String, val pkg: String)
                val items = mutableListOf<AppItem>()
                for (info in installed) {
                    val pkg = info.packageName ?: continue
                    if (pkg == selfPkg) continue
                    val isSystem = (info.flags and ApplicationInfo.FLAG_SYSTEM) != 0
                    val hasLauncher = pm.getLaunchIntentForPackage(pkg) != null
                    if (!isSystem || hasLauncher) {
                        val label = pm.getApplicationLabel(info)?.toString()?.trim().orEmpty()
                        val displayName = if (label.isNotEmpty()) label else pkg
                        items.add(AppItem(displayName, pkg))
                    }
                }
                items.sortWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.name })

                val arr = JSArray()
                for (item in items) {
                    arr.put(JSObject().apply {
                        put("name", item.name)
                        put("packageName", item.pkg)
                    })
                }
                invoke.resolve(JSObject().apply { put("apps", arr) })
            } catch (e: Throwable) {
                invoke.reject("Не удалось получить список приложений: ${e.message}")
            }
        }
    }

    @Command
    fun pickFile(invoke: Invoke) {
        val args = invoke.parseArgs(PickFileArgs::class.java)
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            val mimes = args.mimeTypes
            if (mimes != null && mimes.isNotEmpty() && !(mimes.size == 1 && mimes[0] == "*/*")) {
                putExtra(Intent.EXTRA_MIME_TYPES, mimes)
            }
        }
        startActivityForResult(invoke, intent, "onPickFileResult")
    }

    @ActivityCallback
    fun onPickFileResult(invoke: Invoke, result: ActivityResult) {
        val uri: Uri? = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) {
            invoke.resolve(JSObject().apply { put("cancelled", true) })
            return
        }
        bgExecutor.execute {
            try {
                var displayName = "config.json"
                activity.contentResolver.query(uri, null, null, null, null)?.use { cursor ->
                    if (cursor.moveToFirst()) {
                        val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        if (idx >= 0) {
                            displayName = cursor.getString(idx) ?: displayName
                        }
                    }
                }
                val maxPickBytes = 10 * 1024 * 1024 // 10 MiB cap to prevent OOM
                val bytes = activity.contentResolver.openInputStream(uri)?.use { stream ->
                    val out = java.io.ByteArrayOutputStream()
                    val buf = ByteArray(16384)
                    var total = 0
                    while (true) {
                        val n = stream.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > maxPickBytes) {
                            throw IllegalStateException("Файл слишком большой (лимит 10 МБ)")
                        }
                        out.write(buf, 0, n)
                    }
                    out.toByteArray()
                } ?: throw IllegalStateException("Не удалось открыть выбранный файл")
                val b64 = Base64.encodeToString(bytes, Base64.NO_WRAP)
                invoke.resolve(JSObject().apply {
                    put("cancelled", false)
                    put("name", displayName)
                    put("contentBase64", b64)
                })
            } catch (e: Throwable) {
                invoke.reject("Ошибка чтения файла: ${e.message}")
            }
        }
    }

    @Command
    fun saveFile(invoke: Invoke) {
        val args = invoke.parseArgs(SaveFileArgs::class.java)
        val rawBytes = try {
            Base64.decode(args.contentBase64, Base64.DEFAULT)
        } catch (e: Throwable) {
            invoke.reject("Некорректные данные для сохранения")
            return
        }
        pendingSaveBytes = rawBytes
        pendingSaveFilename = args.filename.ifBlank { "export.json" }

        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = args.mimeType.ifBlank { "application/octet-stream" }
            putExtra(Intent.EXTRA_TITLE, pendingSaveFilename)
        }
        startActivityForResult(invoke, intent, "onSaveFileResult")
    }

    @ActivityCallback
    fun onSaveFileResult(invoke: Invoke, result: ActivityResult) {
        val bytes = pendingSaveBytes
        val fname = pendingSaveFilename
        pendingSaveBytes = null

        val uri: Uri? = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null || bytes == null) {
            invoke.resolve(JSObject().apply { put("cancelled", true) })
            return
        }
        bgExecutor.execute {
            try {
                activity.contentResolver.openOutputStream(uri)?.use { os ->
                    os.write(bytes)
                    os.flush()
                } ?: throw IllegalStateException("Не удалось открыть поток записи")
                invoke.resolve(JSObject().apply {
                    put("cancelled", false)
                    put("savedPath", fname)
                })
            } catch (e: Throwable) {
                invoke.reject("Ошибка сохранения файла: ${e.message}")
            }
        }
    }

    @Command
    fun openUrl(invoke: Invoke) {
        val args = invoke.parseArgs(OpenUrlArgs::class.java)
        val url = args.url.trim()
        if (!url.startsWith("http://") && !url.startsWith("https://")) {
            invoke.reject("Неподдерживаемая ссылка")
            return
        }
        try {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(intent)
            invoke.resolve(JSObject())
        } catch (e: Throwable) {
            invoke.reject("Не удалось открыть браузер: ${e.message}")
        }
    }

    @Command
    fun installApk(invoke: Invoke) {
        val args = invoke.parseArgs(InstallApkArgs::class.java)
        val path = args.apkPath.trim()
        val appCtx = activity.applicationContext
        bgExecutor.execute {
            runCatching { VpnStateProvider.stopBeforeUpdate(appCtx) }
            activity.runOnUiThread {
                val (status, message) = AppUpdateService.launchApkInstaller(activity, path, activity)
                if (status == "error") {
                    invoke.reject(message)
                } else {
                    invoke.resolve(JSObject().apply {
                        put("status", status)
                        put("message", message)
                    })
                }
            }
        }
    }

    private fun updateSnapshotToJs(snap: AppUpdateService.UpdateSnapshot): JSObject {
        return JSObject().apply {
            put("stage", snap.stage)
            put("active", snap.active)
            put("downloaded", snap.downloaded)
            put("total", snap.total)
            put("percent", snap.percent)
            put("speedBps", snap.speedBps)
            put("downloadUrl", snap.downloadUrl)
            put("assetName", snap.assetName)
            put("version", snap.version)
            put("apkPath", snap.apkPath)
            put("error", snap.error)
            put("installerLaunched", snap.installerLaunched)
        }
    }

    @Command
    fun startBackgroundUpdate(invoke: Invoke) {
        val args = invoke.parseArgs(StartBackgroundUpdateArgs::class.java)
        val url = args.downloadUrl.trim()
        if (url.isEmpty()) {
            invoke.reject("URL загрузки обновления пуст")
            return
        }
        try {
            val snap = AppUpdateService.startDownload(
                activity.applicationContext,
                url,
                args.assetName,
                args.expectedSize.coerceAtLeast(0L),
                args.version,
                args.expectedSha256,
            )
            invoke.resolve(updateSnapshotToJs(snap))
        } catch (e: Throwable) {
            invoke.reject("Не удалось запустить фоновую загрузку обновления: ${e.message}")
        }
    }

    @Command
    fun getBackgroundUpdateStatus(invoke: Invoke) {
        val snap = AppUpdateService.getSnapshot()
        invoke.resolve(updateSnapshotToJs(snap))
    }

    @Command
    fun cancelBackgroundUpdate(invoke: Invoke) {
        AppUpdateService.cancelDownload(activity.applicationContext)
        invoke.resolve(JSObject().apply {
            put("ok", true)
        })
    }

    @Command
    fun scanQrCode(invoke: Invoke) {
        try {
            val intent = Intent(activity, QrScannerActivity::class.java)
            startActivityForResult(invoke, intent, "onScanQrResult")
        } catch (e: Throwable) {
            invoke.reject("Не удалось открыть сканер QR-кода: ${e.message}")
        }
    }

    @ActivityCallback
    fun onScanQrResult(invoke: Invoke, result: ActivityResult) {
        val text = result.data?.getStringExtra(QrScannerActivity.EXTRA_QR_TEXT)?.trim().orEmpty()
        if (result.resultCode != Activity.RESULT_OK || text.isEmpty()) {
            invoke.resolve(JSObject().apply {
                put("cancelled", true)
                put("content", "")
            })
            return
        }
        invoke.resolve(JSObject().apply {
            put("cancelled", false)
            put("content", text)
        })
    }

    @Command
    fun getDeviceAndroidId(invoke: Invoke) {
        val androidId = runCatching {
            Settings.Secure.getString(activity.contentResolver, Settings.Secure.ANDROID_ID)
                ?.trim()
                .orEmpty()
        }.getOrDefault("")
        invoke.resolve(JSObject().apply {
            put("androidId", androidId)
        })
    }
}

