package com.neuroveil.vpn2

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    runCatching { NeuroVeilVpnService.ensureNotificationChannelExists(applicationContext) }
  }
}
