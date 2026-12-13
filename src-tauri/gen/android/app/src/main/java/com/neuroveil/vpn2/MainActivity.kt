package com.neuroveil.vpn2

import android.content.Intent
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.enableEdgeToEdge
import java.lang.ref.WeakReference

class MainActivity : TauriActivity() {

  companion object {
    @Volatile
    var isActivityInForeground: Boolean = false
      private set

    @Volatile
    private var activeRef: WeakReference<MainActivity>? = null

    fun updateKeepScreenOn(enabled: Boolean) {
      val act = activeRef?.get() ?: return
      act.runOnUiThread {
        runCatching {
          if (enabled) {
            act.window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          } else {
            act.window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
          }
        }
      }
    }

    fun launchPendingInstallerOnUiThread(apkPath: String): Pair<String, String> {
      val act = activeRef?.get() ?: return Pair("error", "Activity недоступна")
      var result = Pair("error", "Не удалось запустить установщик")
      val latch = java.util.concurrent.CountDownLatch(1)
      act.runOnUiThread {
        try {
          result = AppUpdateService.launchApkInstaller(act, apkPath, act)
        } finally {
          latch.countDown()
        }
      }
      runCatching { latch.await(3, java.util.concurrent.TimeUnit.SECONDS) }
      return result
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    activeRef = WeakReference(this)
    runCatching { NeuroVeilVpnService.ensureNotificationChannelExists(applicationContext) }
    runCatching { AppUpdateService.ensureNotificationChannels(applicationContext) }
    handleUpdateInstallIntent(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleUpdateInstallIntent(intent)
  }

  override fun onResume() {
    super.onResume()
    activeRef = WeakReference(this)
    isActivityInForeground = true
    updateKeepScreenOn(AppUpdateService.isDownloadActive())

    // If a background update finished while the screen was locked or app was minimized,
    // immediately open the Android package installer when the user returns to the app!
    val readyApk = AppUpdateService.consumeReadyApkForAutoInstall(this)
    if (!readyApk.isNullOrBlank()) {
      window?.decorView?.post {
        runCatching { AppUpdateService.launchApkInstaller(this, readyApk, this) }
      }
    }
  }

  override fun onPause() {
    isActivityInForeground = false
    super.onPause()
  }

  override fun onDestroy() {
    if (activeRef?.get() === this) {
      activeRef = null
    }
    super.onDestroy()
  }

  private fun handleUpdateInstallIntent(intent: Intent?) {
    if (intent == null) return
    val shouldInstall = intent.getBooleanExtra(AppUpdateService.EXTRA_TRIGGER_UPDATE_INSTALL, false)
    if (!shouldInstall) return
    val apkPath = intent.getStringExtra(AppUpdateService.EXTRA_APK_PATH)
      ?.trim()
      .orEmpty()
      .ifEmpty { AppUpdateService.getSnapshot().apkPath }
    intent.removeExtra(AppUpdateService.EXTRA_TRIGGER_UPDATE_INSTALL)
    if (apkPath.isNotEmpty()) {
      window?.decorView?.post {
        runCatching { AppUpdateService.launchApkInstaller(this, apkPath, this) }
      }
    }
  }
}
