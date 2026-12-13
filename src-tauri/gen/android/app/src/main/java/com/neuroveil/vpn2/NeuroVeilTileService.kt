package com.neuroveil.vpn2

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import androidx.annotation.RequiresApi
import java.lang.ref.WeakReference

@RequiresApi(Build.VERSION_CODES.N)
class NeuroVeilTileService : TileService() {

    companion object {
        @Volatile
        private var activeTileRef: WeakReference<NeuroVeilTileService>? = null
        private val mainHandler = Handler(Looper.getMainLooper())

        fun requestSync(context: Context) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                activeTileRef?.get()?.let { instance ->
                    mainHandler.post { instance.syncTileUi() }
                }
                runCatching {
                    requestListeningState(
                        context.applicationContext,
                        ComponentName(context.applicationContext, NeuroVeilTileService::class.java)
                    )
                }
            }
        }
    }

    override fun onTileAdded() {
        super.onTileAdded()
        activeTileRef = WeakReference(this)
        syncTileUi()
    }

    override fun onStartListening() {
        super.onStartListening()
        activeTileRef = WeakReference(this)
        syncTileUi()
    }

    override fun onStopListening() {
        if (activeTileRef?.get() === this) {
            activeTileRef = null
        }
        super.onStopListening()
    }

    override fun onClick() {
        super.onClick()
        try {
            if (NeuroVeilVpnService.isRunning || NeuroVeilVpnService.isConnecting) {
                NeuroVeilVpnService.stopActiveService(applicationContext)
                syncTileUi(forceActive = false)
                return
            }

            val hasConfig = NeuroVeilVpnService.hasSavedConfig(applicationContext)
            if (!hasConfig) {
                launchMainAppWithCollapse()
                return
            }

            val prepareIntent = runCatching { VpnService.prepare(this) }.getOrNull()
            if (prepareIntent == null) {
                // Start directly from TileService.onClick() without launching an Activity or collapsing the shade.
                val started = NeuroVeilVpnService.startFromTile(applicationContext)
                if (started) {
                    syncTileUi(forceActive = true)
                    return
                }
            }

            // Fallback to foreground Activity trampoline only when VPN permission is needed
            // or the OS blocked foreground-service launch from the background tile.
            val toggleIntent = Intent(this, TileVpnToggleActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
            }
            syncTileUi(forceActive = true)
            launchActivityWithCollapse(toggleIntent, requestCode = 2026)
        } catch (_: Throwable) {
            syncTileUi()
        }
    }

    private fun launchMainAppWithCollapse() {
        runCatching {
            val launchIntent = packageManager.getLaunchIntentForPackage(packageName)?.apply {
                addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or
                        Intent.FLAG_ACTIVITY_CLEAR_TOP or
                        Intent.FLAG_ACTIVITY_SINGLE_TOP
                )
            } ?: Intent(this, MainActivity::class.java).apply {
                addFlags(
                    Intent.FLAG_ACTIVITY_NEW_TASK or
                        Intent.FLAG_ACTIVITY_CLEAR_TOP or
                        Intent.FLAG_ACTIVITY_SINGLE_TOP
                )
            }
            launchActivityWithCollapse(launchIntent, requestCode = 2025)
        }
    }

    private fun launchActivityWithCollapse(intent: Intent, requestCode: Int) {
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                val pending = PendingIntent.getActivity(
                    this,
                    requestCode,
                    intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
                )
                startActivityAndCollapse(pending)
            } else {
                @Suppress("DEPRECATION")
                startActivityAndCollapse(intent)
            }
        }
    }

    fun syncTileUi(forceActive: Boolean? = null) {
        runCatching {
            val tile = qsTile ?: return
            val running = NeuroVeilVpnService.isRunning
            val connecting = NeuroVeilVpnService.isConnecting
            val active = forceActive ?: (running || connecting)
            val hasCfg = NeuroVeilVpnService.hasSavedConfig(applicationContext)
            val profileName = if (running || connecting) {
                NeuroVeilVpnService.currentProfileName
            } else {
                NeuroVeilVpnService.getSavedProfileName(applicationContext)
            }

            tile.state = if (active) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
            tile.label = "NeuroVeil VPN"
            tile.icon = Icon.createWithResource(this, R.drawable.ic_qs_tile)

            val subtitleText = when {
                running -> profileName.ifBlank { "Вкл" }
                connecting || active -> "Подкл. • ${profileName.ifBlank { "VPN" }}"
                hasCfg -> "Выкл • $profileName"
                else -> "Нет профиля"
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                tile.subtitle = subtitleText
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                tile.stateDescription = subtitleText
            }
            tile.updateTile()
        }
    }
}
