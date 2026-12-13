package com.neuroveil.vpn2

import android.app.Activity
import android.content.Intent
import android.net.VpnService
import android.os.Bundle
import androidx.core.content.ContextCompat

/**
 * Transparent foreground trampoline started from NeuroVeilTileService only when
 * VpnService.prepare() consent is required or background FGS launch was blocked.
 */
class TileVpnToggleActivity : Activity() {

    companion object {
        private const val REQ_VPN_PREPARE = 4041
    }

    private fun startVpnServiceFromForeground() {
        val intent = Intent(this, NeuroVeilVpnService::class.java).apply {
            action = NeuroVeilVpnService.ACTION_START
            putExtra(NeuroVeilVpnService.EXTRA_FROM_TILE, true)
        }
        ContextCompat.startForegroundService(this, intent)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        try {
            val snap = VpnStateProvider.queryStatus(applicationContext, drainLogs = false)
            if (!snap.hasSavedConfig) {
                openMainApp()
                return
            }

            val prepareIntent = runCatching { VpnService.prepare(this) }.getOrNull()
            if (prepareIntent != null) {
                try {
                    @Suppress("DEPRECATION")
                    startActivityForResult(prepareIntent, REQ_VPN_PREPARE)
                } catch (_: Throwable) {
                    openMainApp()
                }
                return
            }

            startVpnServiceFromForeground()
            scheduleFinish()
        } catch (_: Throwable) {
            NeuroVeilTileService.requestSync(applicationContext)
            finishWithoutAnim()
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        try {
            if (requestCode == REQ_VPN_PREPARE && resultCode == RESULT_OK) {
                startVpnServiceFromForeground()
            } else {
                NeuroVeilTileService.requestSync(applicationContext)
            }
        } catch (_: Throwable) {
            NeuroVeilTileService.requestSync(applicationContext)
        }
        finishWithoutAnim()
    }

    private fun openMainApp() {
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
            startActivity(launchIntent)
        }
        finishWithoutAnim()
    }

    private fun scheduleFinish() {
        val decor = runCatching { window?.decorView }.getOrNull()
        if (decor != null) {
            decor.postDelayed({ finishWithoutAnim() }, 60L)
        } else {
            finishWithoutAnim()
        }
    }

    private fun finishWithoutAnim() {
        runCatching {
            if (!isFinishing && !isDestroyed) {
                finish()
                @Suppress("DEPRECATION")
                overridePendingTransition(0, 0)
            }
        }
    }
}
