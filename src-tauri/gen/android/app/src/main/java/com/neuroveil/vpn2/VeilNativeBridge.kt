package com.neuroveil.vpn2

import org.json.JSONArray
import org.json.JSONObject

/**
 * JNI bridge to the native pure-Rust `veil-proto` engine compiled inside
 * `libneuroveil_vpn_v2_lib.so`. Runs directly inside the `:vpn` process
 * (which is excluded from the Android TUN via `addDisallowedApplication`),
 * providing full native QUIC/H3 (BBR + RFC 9221 DATAGRAM) + H2 Stealth Fallback
 * for Veil Hybrid, and TLS 1.3 H2 Multiplex / Split-HTTP (<10 KB) for Obscure Stealth.
 */
object VeilNativeBridge {
    @Volatile
    private var loaded: Boolean = false

    @Volatile
    private var loadError: String? = null

    @Synchronized
    private fun ensureLoaded() {
        if (loaded) return
        try {
            System.loadLibrary("neuroveil_vpn_v2_lib")
            loaded = true
            loadError = null
        } catch (t: Throwable) {
            loadError = t.message ?: t.toString()
            throw IllegalStateException("Не удалось загрузить нативную библиотеку Veil/Obscure: ${loadError}", t)
        }
    }

    @JvmStatic
    private external fun nativeStartVeil(configJson: String): String

    @JvmStatic
    private external fun nativeStopVeil()

    @JvmStatic
    private external fun nativeDrainLogs(): String

    @JvmStatic
    private external fun nativeGetTransportInfo(): String

    fun start(configMeta: JSONObject): Int {
        ensureLoaded()
        val raw = nativeStartVeil(configMeta.toString())
        val resp = JSONObject(raw)
        if (!resp.optBoolean("ok", false)) {
            val err = resp.optString("error", "Неизвестная ошибка запуска Veil/Obscure")
            throw IllegalStateException(err)
        }
        val port = resp.optInt("localPort", 0)
        if (port <= 0) {
            throw IllegalStateException("Некорректный локальный порт Veil/Obscure ($port)")
        }
        return port
    }

    fun stop() {
        if (!loaded) return
        runCatching { nativeStopVeil() }
    }

    fun drainLogs(): List<String> {
        if (!loaded) return emptyList()
        return runCatching {
            val raw = nativeDrainLogs()
            if (raw.isBlank() || raw == "[]") return emptyList()
            val arr = JSONArray(raw)
            val out = ArrayList<String>(arr.length())
            for (i in 0 until arr.length()) {
                val item = arr.optString(i, "")
                if (item.isNotBlank()) out.add(item)
            }
            out
        }.getOrDefault(emptyList())
    }

    fun getTransportInfo(): String? {
        if (!loaded) return null
        return runCatching {
            nativeGetTransportInfo().trim().takeIf { it.isNotEmpty() }
        }.getOrNull()
    }
}
