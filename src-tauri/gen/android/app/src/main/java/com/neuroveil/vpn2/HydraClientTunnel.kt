package com.neuroveil.vpn2

import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URI
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.text.SimpleDateFormat
import java.util.ArrayDeque
import java.util.Locale
import java.util.TimeZone
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import javax.net.ssl.SSLContext
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManager
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/**
 * Native Android Enigma v2 "Hydra" TLS 1.3 Micro-Flow Gateway running inside :vpn service.
 * Wire-compatible byte-for-byte with Rust client (`hydra.rs`) and VPS daemon (`hydra_srv.c`).
 * Defeats 16 KB TCP cutoff DPI and SNI-based TSPU blocking via short-lived micro-flows and
 * automatic Happy-Eyeballs SNI-less / SNI TLS 1.3 negotiation.
 */
class HydraClientTunnel private constructor(
    val localWgPort: Int,
    private val localSock: DatagramSocket,
    private val stopFlag: AtomicBoolean,
    private val threads: List<Thread>,
    private val onStop: () -> Unit,
) {
    @Volatile
    var lastSummary: String? = null
        private set

    fun stop() {
        if (!stopFlag.compareAndSet(false, true)) return
        runCatching { localSock.close() }
        for (t in threads) {
            runCatching { t.interrupt() }
        }
        runCatching { onStop() }
    }

    companion object {
        private const val HYDRA_TIME_SLOT_SECS = 30L
        private const val HYDRA_TAG_LEN = 16
        private val AUTH_LABEL = "HYDRA_V2_AUTH".toByteArray(Charsets.US_ASCII)
        private val ROT_LABEL = "HYDRA_V2_ROT".toByteArray(Charsets.US_ASCII)
        private val C2S_LABEL = "HYDRA_V2_C2S".toByteArray(Charsets.US_ASCII)
        private val S2C_LABEL = "HYDRA_V2_S2C".toByteArray(Charsets.US_ASCII)

        private val DECOY_PATHS = arrayOf(
            "/api/v2/sync",
            "/api/v2/telemetry",
            "/cdn/v1/chunk",
            "/static/metrics",
            "/v1/events/batch",
        )

        private const val TLS_MODE_AUTO = 0
        private const val TLS_MODE_NO_SNI = 1
        private const val TLS_MODE_WITH_SNI = 2

        private val CLOCK_SWEEP_BATCHES: Array<IntArray> = arrayOf(
            intArrayOf(-3, 3, -6, 6),       // ±1..±3.5 min (hits in 1 RTT!)
            intArrayOf(-9, 9, -12, 12),     // ±3.5..±6.5 min
            intArrayOf(-15, 15, -18, 18),   // ±6.5..±9.5 min
            intArrayOf(-21, 21, -24, 24),   // ±9.5..±12.5 min
            intArrayOf(-27, 27, -30, 30),   // ±12.5..±15.5 min
            intArrayOf(-33, 33, -36, 36),   // ±15.5..±18.5 min
            intArrayOf(-39, 39, -42, 42),   // ±18.5..±21.5 min
            intArrayOf(-60, 60, -120, 120), // ±30 min, ±1 hour
            intArrayOf(-180, 180, -240, 240), // ±1.5h, ±2h
            intArrayOf(-360, 360, -480, 480), // ±3h, ±4h
            intArrayOf(-720, 720, -1440, 1440), // ±6h, ±12h
        )

        private class HydraHttpStatusException(
            val statusCode: Int,
            val statusLine: String,
            val serverDateEpochSecs: Long?,
        ) : IllegalStateException("Hydra non-200 HTTP status: $statusLine")

        private fun parseHttpDateToEpochSecs(raw: String): Long? {
            val s = raw.trim()
            if (s.isEmpty()) return null
            val patterns = arrayOf(
                "EEE, dd MMM yyyy HH:mm:ss zzz",
                "EEE, dd-MMM-yy HH:mm:ss zzz",
                "EEE MMM d HH:mm:ss yyyy",
            )
            for (pat in patterns) {
                val parsed = runCatching {
                    val fmt = SimpleDateFormat(pat, Locale.US)
                    fmt.timeZone = TimeZone.getTimeZone("GMT")
                    fmt.parse(s)?.time
                }.getOrNull()
                if (parsed != null && parsed > 0L) {
                    return parsed / 1000L
                }
            }
            return null
        }

        private fun formatSignedSecs(secs: Long): String =
            if (secs >= 0L) "+$secs" else "$secs"

        private data class ResolvedTarget(
            val address: InetAddress,
            val port: Int,
            val tlsSni: String,
            val httpHost: String,
            val pathPrefix: String,
            val useTls: Boolean,
            val forceSni: Boolean,
        )

        private data class DerivedKeys(
            val c2sKey: ByteArray,
            val s2cKey: ByteArray,
            val c2sNonce: ByteArray,
            val s2cNonce: ByteArray,
            val r1: Int,
            val r2: Int,
            val r3: Int,
        )

        private data class MicroflowResult(
            val rxPackets: List<ByteArray>,
            val hasMore: Boolean,
            val r1: Int,
            val r2: Int,
            val r3: Int,
            val canReuse: Boolean,
        )

        private data class HttpResp(
            val body: ByteArray,
            val serverKeepAlive: Boolean,
            val wireBytes: Int,
        )

        private class HydraConn(
            val socket: Socket,
            val input: InputStream,
            val output: OutputStream,
            val createdMs: Long,
            @Volatile var lastUsedMs: Long = createdMs,
            @Volatile var bytesUsed: Int = 0,
            @Volatile var reqCount: Int = 0,
        )

        private fun parseCertSha256Hex(raw: String): ByteArray {
            val cleaned = raw.trim().replace(":", "").replace(" ", "").lowercase(Locale.US)
            if (cleaned.length != 64 || !cleaned.all { it in '0'..'9' || it in 'a'..'f' }) {
                throw IllegalArgumentException("Некорректный SHA-256 отпечаток сертификата Hydra")
            }
            val out = ByteArray(32)
            for (i in 0 until 32) {
                out[i] = cleaned.substring(i * 2, i * 2 + 2).toInt(16).toByte()
            }
            return out
        }

        private fun buildPinnedSslFactory(expectedSha256: ByteArray): SSLSocketFactory {
            val pinnedTm = object : X509TrustManager {
                override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                    throw CertificateException("Client certificates not supported")
                }

                override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                    if (chain.isNullOrEmpty()) {
                        throw CertificateException("Empty server certificate chain")
                    }
                    val actual = MessageDigest.getInstance("SHA-256").digest(chain[0].encoded)
                    if (!MessageDigest.isEqual(actual, expectedSha256)) {
                        throw CertificateException("Hydra server certificate SHA-256 pin mismatch")
                    }
                }

                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
            }
            val ctx = runCatching { SSLContext.getInstance("TLSv1.3") }
                .getOrElse { SSLContext.getInstance("TLS") }
            ctx.init(null, arrayOf<TrustManager>(pinnedTm), SecureRandom())
            return ctx.socketFactory
        }

        private val systemSslFactory: SSLSocketFactory by lazy {
            val tmf = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
            tmf.init(null as java.security.KeyStore?)
            val ctx = runCatching { SSLContext.getInstance("TLSv1.3") }
                .getOrElse { SSLContext.getInstance("TLS") }
            ctx.init(null, tmf.trustManagers, SecureRandom())
            ctx.socketFactory
        }

        private fun isIpLiteral(raw: String): Boolean {
            val s = raw.trim().trimStart('[').trimEnd(']')
            if (s.isEmpty()) return false
            if (s.contains(':')) return true
            return s.all { it.isDigit() || it == '.' }
        }

        private fun resolveAddrDualStack(host: String): InetAddress {
            val clean = host.trim().trimStart('[').trimEnd(']')
            val all = InetAddress.getAllByName(clean)
            if (all.isEmpty()) {
                throw IllegalStateException("Не удалось разрешить адрес Hydra: $host")
            }
            return all.firstOrNull { it is Inet4Address } ?: all[0]
        }

        private fun resolveTarget(
            serverHost: String,
            serverPort: Int,
            sni: String,
            relayUrl: String,
        ): ResolvedTarget {
            val trimmedRelay = relayUrl.trim()
            if (trimmedRelay.isNotEmpty()) {
                val uri = URI(trimmedRelay)
                val scheme = uri.scheme?.lowercase() ?: ""
                if (scheme != "https") {
                    throw IllegalStateException("Ретранслятор Hydra поддерживает только защищённый HTTPS (http:// запрещён)")
                }
                val rawHost = uri.host ?: throw IllegalStateException("В URL ретранслятора Hydra не указан хост")
                val cleanHost = rawHost.trimStart('[').trimEnd(']')
                val port = if (uri.port > 0) uri.port else 443
                val addr = resolveAddrDualStack(cleanHost)
                val httpHost = if (port == 443) {
                    rawHost
                } else {
                    "$rawHost:$port"
                }
                val prefix = (uri.rawPath ?: "").trimEnd('/')
                val isDomainRelay = !isIpLiteral(cleanHost)
                return ResolvedTarget(
                    address = addr,
                    port = port,
                    tlsSni = cleanHost,
                    httpHost = httpHost,
                    pathPrefix = prefix,
                    useTls = true,
                    forceSni = isDomainRelay,
                )
            }

            val cleanHost = serverHost.trim().trimStart('[').trimEnd(']')
            val addr = resolveAddrDualStack(cleanHost)
            val effectiveSni = when {
                sni.trim().isNotEmpty() -> sni.trim()
                isIpLiteral(cleanHost) -> "www.microsoft.com"
                else -> cleanHost
            }
            val httpHost = if (serverPort == 443) effectiveSni else "$effectiveSni:$serverPort"
            return ResolvedTarget(
                address = addr,
                port = serverPort,
                tlsSni = effectiveSni,
                httpHost = httpHost,
                pathPrefix = "",
                useTls = true,
                forceSni = false,
            )
        }

        private fun toHexLower(bytes: ByteArray): String {
            val hex = "0123456789abcdef"
            val sb = StringBuilder(bytes.size * 2)
            for (b in bytes) {
                val v = b.toInt() and 0xFF
                sb.append(hex[v ushr 4])
                sb.append(hex[v and 0x0F])
            }
            return sb.toString()
        }

        private fun buildToken(
            kb: EnigmaClientTunnel.Companion.Keybook,
            sessionId: Long,
            reqNonce8: ByteArray,
            nowSecs: Long,
        ): Pair<ByteArray, Long> {
            val slot = nowSecs / HYDRA_TIME_SLOT_SECS
            val sidBe = EnigmaClientTunnel.longToBe(sessionId)
            val slotBe = EnigmaClientTunnel.longToBe(slot)
            val mac = EnigmaClientTunnel.hmacSha256(
                kb.hintKey,
                AUTH_LABEL,
                slotBe,
                sidBe,
                reqNonce8,
            )
            val token = ByteArray(32)
            System.arraycopy(sidBe, 0, token, 0, 8)
            System.arraycopy(reqNonce8, 0, token, 8, 8)
            System.arraycopy(mac, 0, token, 16, 16)
            return token to slot
        }

        private fun deriveKeys(
            kb: EnigmaClientTunnel.Companion.Keybook,
            slot: Long,
            token: ByteArray,
        ): DerivedKeys {
            val slotBe = EnigmaClientTunnel.longToBe(slot)
            val sidAndNonce = token.copyOfRange(0, 16)
            val reqNonce = token.copyOfRange(8, 16)

            val rotHash = EnigmaClientTunnel.hmacSha256(kb.masterKey, ROT_LABEL, slotBe, sidAndNonce)
            val r1 = rotHash[0].toInt() and 0xFF
            val r2 = rotHash[1].toInt() and 0xFF
            val r3 = rotHash[2].toInt() and 0xFF

            val c2sKey = EnigmaClientTunnel.hmacSha256(
                kb.masterKey,
                C2S_LABEL,
                kb.rotor(r1),
                kb.rotor(r2),
                kb.rotor(r3),
                reqNonce,
            )
            val s2cKey = EnigmaClientTunnel.hmacSha256(
                kb.masterKey,
                S2C_LABEL,
                kb.rotor(r1),
                kb.rotor(r2),
                kb.rotor(r3),
                reqNonce,
            )

            val c2sNonce = ByteArray(12)
            c2sNonce[0] = 0x43; c2sNonce[1] = 0x32; c2sNonce[2] = 0x53; c2sNonce[3] = 0x02
            System.arraycopy(reqNonce, 0, c2sNonce, 4, 8)

            val s2cNonce = ByteArray(12)
            s2cNonce[0] = 0x53; s2cNonce[1] = 0x32; s2cNonce[2] = 0x43; s2cNonce[3] = 0x02
            System.arraycopy(reqNonce, 0, s2cNonce, 4, 8)

            return DerivedKeys(c2sKey, s2cKey, c2sNonce, s2cNonce, r1, r2, r3)
        }

        private fun sealBatch(
            kb: EnigmaClientTunnel.Companion.Keybook,
            c2sKey: ByteArray,
            c2sNonce: ByteArray,
            token: ByteArray,
            packets: List<ByteArray>,
        ): ByteArray {
            val padLen = 8 + ((token[14].toInt() and 0xFF) % 25)
            val payloadBytes = packets.sumOf { 2 + it.size }
            val pt = ByteArray(4 + payloadBytes + padLen)
            pt[0] = 0
            pt[1] = padLen.toByte()
            val cnt = packets.size
            pt[2] = ((cnt ushr 8) and 0xFF).toByte()
            pt[3] = (cnt and 0xFF).toByte()
            var pos = 4
            for (pkt in packets) {
                val len = pkt.size
                pt[pos++] = ((len ushr 8) and 0xFF).toByte()
                pt[pos++] = (len and 0xFF).toByte()
                System.arraycopy(pkt, 0, pt, pos, len)
                pos += len
            }
            val coff = ((token[10].toInt() and 0xFF) shl 8) or (token[11].toInt() and 0xFF)
            kb.copyCorpus(coff, pt, pos, padLen)
            val aad = token.copyOfRange(0, 16)
            return EnigmaClientTunnel.aeadSeal(c2sKey, c2sNonce, aad, pt)
        }

        private fun openBatch(
            s2cKey: ByteArray,
            s2cNonce: ByteArray,
            token: ByteArray,
            ctAndTag: ByteArray,
        ): Pair<List<ByteArray>, Boolean> {
            if (ctAndTag.size < HYDRA_TAG_LEN + 4) {
                throw IllegalStateException("Hydra response too short (${ctAndTag.size}B)")
            }
            val aad = token.copyOfRange(0, 16)
            val pt = EnigmaClientTunnel.aeadOpen(s2cKey, s2cNonce, aad, ctAndTag)
                ?: throw IllegalStateException("Hydra AEAD auth failed")
            if (pt.size < 4) {
                throw IllegalStateException("Hydra batch header truncated")
            }
            val hasMore = (pt[0].toInt() and 0x01) != 0
            val pktCount = ((pt[2].toInt() and 0xFF) shl 8) or (pt[3].toInt() and 0xFF)
            val packets = ArrayList<ByteArray>(pktCount.coerceAtMost(64))
            var pos = 4
            for (i in 0 until pktCount) {
                if (pos + 2 > pt.size) break
                val plen = ((pt[pos].toInt() and 0xFF) shl 8) or (pt[pos + 1].toInt() and 0xFF)
                pos += 2
                if (plen <= 0 || pos + plen > pt.size) break
                packets.add(pt.copyOfRange(pos, pos + plen))
                pos += plen
            }
            return packets to hasMore
        }

        private class AndroidTlsDialer(
            private val target: ResolvedTarget,
            certSha256: String,
            private val protectSocket: (Socket) -> Boolean,
            private val logFn: (String) -> Unit,
        ) {
            private val pinnedSha256: ByteArray? =
                if (!target.forceSni && certSha256.trim().isNotEmpty()) {
                    parseCertSha256Hex(certSha256)
                } else {
                    null
                }
            private val useSystemWebPki: Boolean = target.forceSni || pinnedSha256 == null
            private val sslFactory: SSLSocketFactory =
                if (useSystemWebPki) systemSslFactory else buildPinnedSslFactory(pinnedSha256!!)
            private val mode = AtomicInteger(if (useSystemWebPki) TLS_MODE_WITH_SNI else TLS_MODE_AUTO)
            private val consecFails = AtomicInteger(0)
            private val raceExecutor = Executors.newCachedThreadPool { r ->
                Thread(r, "nv-hydra-tls-race").apply { isDaemon = true }
            }

            fun close() {
                runCatching { raceExecutor.shutdownNow() }
            }

            fun dialTlsMode(useSni: Boolean): HydraConn {
                val rawSock = Socket()
                try {
                    rawSock.tcpNoDelay = true
                    rawSock.soTimeout = 4500
                    protectSocket(rawSock)
                    rawSock.connect(InetSocketAddress(target.address, target.port), 4000)

                    val effectiveUseSni = useSni || useSystemWebPki
                    val sniHost = if (effectiveUseSni) target.tlsSni else null
                    val sslSock = sslFactory.createSocket(rawSock, sniHost, target.port, true) as SSLSocket
                    sslSock.tcpNoDelay = true
                    sslSock.soTimeout = 5000
                    val params = sslSock.sslParameters
                    runCatching { params.applicationProtocols = arrayOf("http/1.1") }
                    if (effectiveUseSni) {
                        runCatching { params.serverNames = listOf(SNIHostName(target.tlsSni)) }
                    } else {
                        // Explicitly strip SNI extension for pinned IP-literal TLS 1.3 (bypasses TSPU SNI filter)
                        runCatching { params.serverNames = emptyList() }
                    }
                    if (useSystemWebPki) {
                        params.endpointIdentificationAlgorithm = "HTTPS"
                    }
                    sslSock.sslParameters = params
                    sslSock.startHandshake()

                    return HydraConn(
                        socket = sslSock,
                        input = sslSock.inputStream,
                        output = sslSock.outputStream,
                        createdMs = System.currentTimeMillis(),
                    )
                } catch (e: Throwable) {
                    runCatching { rawSock.close() }
                    throw e
                }
            }

            fun open(): HydraConn {
                if (useSystemWebPki) {
                    return dialTlsMode(true)
                }

                val cur = mode.get()
                if (cur == TLS_MODE_AUTO) {
                    val latch = CountDownLatch(1)
                    val winner = AtomicReference<Pair<HydraConn, Int>?>(null)
                    val doneCnt = AtomicInteger(0)
                    val errRef = AtomicReference<Throwable?>(null)

                    fun launchBranch(useSni: Boolean, modeVal: Int) {
                        raceExecutor.execute {
                            var st: HydraConn? = null
                            try {
                                st = dialTlsMode(useSni)
                                if (winner.compareAndSet(null, st to modeVal)) {
                                    st = null
                                    latch.countDown()
                                }
                            } catch (t: Throwable) {
                                errRef.compareAndSet(null, t)
                            } finally {
                                st?.let { runCatching { it.socket.close() } }
                                if (doneCnt.incrementAndGet() >= 2) {
                                    latch.countDown()
                                }
                            }
                        }
                    }

                    launchBranch(false, TLS_MODE_NO_SNI)
                    launchBranch(true, TLS_MODE_WITH_SNI)
                    latch.await(4500, TimeUnit.MILLISECONDS)

                    val win = winner.get()
                    if (win != null) {
                        val (stream, chosen) = win
                        val locked = mode.compareAndSet(TLS_MODE_AUTO, chosen)
                        consecFails.set(0)
                        if (locked) {
                            if (chosen == TLS_MODE_NO_SNI) {
                                logFn("[Hydra Android] Автовыбор TLS 1.3: без SNI (IP-literal, обход SNI-блокировки DPI)")
                            } else {
                                logFn("[Hydra Android] Автовыбор TLS 1.3: SNI=${target.tlsSni}")
                            }
                        }
                        return stream
                    }
                    throw errRef.get() ?: IllegalStateException("Hydra TLS handshake timeout (auto)")
                }

                val useSni = (cur == TLS_MODE_WITH_SNI)
                return try {
                    val s = dialTlsMode(useSni)
                    consecFails.set(0)
                    s
                } catch (e: Throwable) {
                    if (consecFails.incrementAndGet() >= 2) {
                        mode.set(TLS_MODE_AUTO)
                        consecFails.set(0)
                    }
                    throw e
                }
            }
        }

        private fun findHeaderEnd(buf: ByteArray, len: Int): Int {
            for (i in 0..len - 4) {
                if (buf[i] == 13.toByte() && buf[i + 1] == 10.toByte() &&
                    buf[i + 2] == 13.toByte() && buf[i + 3] == 10.toByte()
                ) {
                    return i
                }
            }
            return -1
        }

        private fun readHttpResponseBody(input: InputStream): HttpResp {
            val raw = ByteArrayOutputStream(4096)
            val tmp = ByteArray(4096)
            var headerEnd = -1
            var contentLength = -1
            var serverKeepAlive = false

            while (true) {
                val n = try {
                    input.read(tmp)
                } catch (e: Throwable) {
                    if (headerEnd >= 0) {
                        val have = raw.size() - headerEnd
                        if (if (contentLength >= 0) have >= contentLength else have > 0) {
                            break
                        }
                    }
                    throw e
                }
                if (n <= 0) break
                raw.write(tmp, 0, n)

                val allBytes = raw.toByteArray()
                if (headerEnd < 0) {
                    val pos = findHeaderEnd(allBytes, allBytes.size)
                    if (pos >= 0) {
                        headerEnd = pos + 4
                        val hdrStr = String(allBytes, 0, pos, Charsets.US_ASCII)
                        val firstLine = hdrStr.lineSequence().firstOrNull()?.trim() ?: ""
                        val statusCode = firstLine.split(' ').getOrNull(1)?.toIntOrNull() ?: 0
                        var serverDateSecs: Long? = null
                        for (line in hdrStr.lineSequence()) {
                            val idx = line.indexOf(':')
                            if (idx > 0) {
                                val k = line.substring(0, idx).trim()
                                val v = line.substring(idx + 1).trim()
                                if (k.equals("Content-Length", ignoreCase = true)) {
                                    v.toIntOrNull()?.let { contentLength = it }
                                } else if (k.equals("Connection", ignoreCase = true)) {
                                    if (v.equals("keep-alive", ignoreCase = true)) {
                                        serverKeepAlive = true
                                    } else if (v.equals("close", ignoreCase = true)) {
                                        serverKeepAlive = false
                                    }
                                } else if (k.equals("Date", ignoreCase = true)) {
                                    serverDateSecs = parseHttpDateToEpochSecs(v)
                                }
                            }
                        }
                        if (statusCode != 200) {
                            throw HydraHttpStatusException(statusCode, firstLine, serverDateSecs)
                        }
                    }
                }
                if (headerEnd >= 0 && contentLength >= 0 && allBytes.size >= headerEnd + contentLength) {
                    val totalWire = headerEnd + contentLength
                    return HttpResp(
                        body = allBytes.copyOfRange(headerEnd, totalWire),
                        serverKeepAlive = serverKeepAlive && allBytes.size == totalWire,
                        wireBytes = totalWire,
                    )
                }
                if (allBytes.size > 131072) {
                    throw IllegalStateException("Hydra HTTP response too large")
                }
            }

            if (headerEnd >= 0) {
                val all = raw.toByteArray()
                return HttpResp(
                    body = all.copyOfRange(headerEnd, all.size),
                    serverKeepAlive = false,
                    wireBytes = all.size,
                )
            }
            throw IllegalStateException("Hydra incomplete HTTP response")
        }

        private fun executeMicroflow(
            conn: HydraConn,
            target: ResolvedTarget,
            kb: EnigmaClientTunnel.Companion.Keybook,
            sessionId: Long,
            txPackets: List<ByteArray>,
            rxBudget: Int,
            waitMs: Int,
            requestKeepAlive: Boolean,
            rng: SecureRandom,
            clockOffsetSecs: Long,
        ): MicroflowResult {
            val reqNonce = ByteArray(8)
            rng.nextBytes(reqNonce)
            val nowSecs = ((System.currentTimeMillis() / 1000L) + clockOffsetSecs).coerceAtLeast(0L)
            val (token, slot) = buildToken(kb, sessionId, reqNonce, nowSecs)
            val keys = deriveKeys(kb, slot, token)

            val body = if (txPackets.isEmpty()) {
                ByteArray(0)
            } else {
                sealBatch(kb, keys.c2sKey, keys.c2sNonce, token, txPackets)
            }

            val pathBase = DECOY_PATHS[(reqNonce[0].toInt() and 0xFF) % DECOY_PATHS.size]
            val fullPath = if (target.pathPrefix.isEmpty()) pathBase else "${target.pathPrefix}$pathBase"
            val sidHex = toHexLower(token)
            val connHdr = if (requestKeepAlive) "keep-alive" else "close"

            val hdr = buildString {
                append("POST ").append(fullPath).append(" HTTP/1.1\r\n")
                append("Host: ").append(target.httpHost).append("\r\n")
                append("User-Agent: Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36\r\n")
                append("Accept: application/octet-stream, */*\r\n")
                append("Content-Type: application/octet-stream\r\n")
                append("Cookie: _nv_sid=").append(sidHex)
                    .append("; _nv_b=").append(rxBudget)
                    .append("; _nv_w=").append(waitMs).append("\r\n")
                append("Content-Length: ").append(body.size).append("\r\n")
                append("Connection: ").append(connHdr).append("\r\n\r\n")
            }.toByteArray(Charsets.US_ASCII)

            val reqBuf = ByteArray(hdr.size + body.size)
            System.arraycopy(hdr, 0, reqBuf, 0, hdr.size)
            if (body.isNotEmpty()) {
                System.arraycopy(body, 0, reqBuf, hdr.size, body.size)
            }

            conn.output.write(reqBuf)
            conn.output.flush()

            val resp = readHttpResponseBody(conn.input)
            conn.lastUsedMs = System.currentTimeMillis()
            conn.reqCount = conn.reqCount + 1
            conn.bytesUsed = conn.bytesUsed + reqBuf.size + resp.wireBytes

            val (rxPkts, hasMore) = openBatch(keys.s2cKey, keys.s2cNonce, token, resp.body)
            val canReuse = requestKeepAlive && resp.serverKeepAlive
            return MicroflowResult(rxPkts, hasMore, keys.r1, keys.r2, keys.r3, canReuse)
        }

        fun start(
            serverHost: String,
            serverPort: Int,
            sni: String,
            relayUrl: String,
            certSha256: String = "",
            maxChunkKb: Int,
            poolSizeRaw: Int,
            keybookBase64: String,
            protectSocket: (Socket) -> Boolean,
            logFn: (String) -> Unit,
            excludePort: Int = 0,
        ): HydraClientTunnel {
            val kb = EnigmaClientTunnel.Companion.Keybook.fromBase64(keybookBase64)
            val target = resolveTarget(serverHost, serverPort, sni, relayUrl)
            val maxChunkBytes = (maxChunkKb.coerceIn(4, 14)) * 1024
            val poolSize = poolSizeRaw.coerceIn(2, 16)

            var localSock = DatagramSocket(0, InetAddress.getByName("127.0.0.1"))
            if (excludePort > 0 && localSock.localPort == excludePort) {
                val alt = runCatching { DatagramSocket(0, InetAddress.getByName("127.0.0.1")) }.getOrNull()
                if (alt != null) {
                    runCatching { localSock.close() }
                    localSock = alt
                }
            }
            localSock.apply {
                soTimeout = 250
                receiveBufferSize = 2 * 1024 * 1024
                sendBufferSize = 2 * 1024 * 1024
            }
            val localWgPort = localSock.localPort

            val rng = SecureRandom()
            val sessionId = rng.nextLong()
            val stopFlag = AtomicBoolean(false)

            val txQueue = ArrayDeque<ByteArray>(512)
            val txLock = Object()
            val lastLocalPeer = AtomicReference<InetSocketAddress?>(null)

            val maxPoolCap = poolSize.coerceAtLeast(8)
            val poolLock = Object()
            val reusablePool = ArrayDeque<HydraConn>(poolSize)
            val prewarmPool = ArrayDeque<HydraConn>(maxPoolCap + 2)
            val prewarmWake = Object()
            val prewarmInFlight = AtomicInteger(0)

            val lastActivityMs = AtomicLong(0L)
            val mfCompleted = AtomicLong(0L)
            val mfErrors = AtomicLong(0L)
            val burstSignal = AtomicLong(0L)
            val clockOffsetSecs = AtomicLong(0L)
            val clockSyncLock = Object()
            var lastClockSyncSuccessMs = 0L
            var lastClockSyncFailMs = 0L

            val dialer = AndroidTlsDialer(target, certSha256, protectSocket, logFn)
            val dialExecutor = Executors.newFixedThreadPool(5) { r ->
                Thread(r, "nv-hydra-dial-$localWgPort").apply { isDaemon = true }
            }
            val threads = ArrayList<Thread>(poolSize + 2)
            lateinit var holder: HydraClientTunnel

            fun popReusable(txBytes: Int, safeConnBudget: Int): HydraConn? {
                val toClose = ArrayList<HydraConn>()
                var picked: HydraConn? = null
                val now = System.currentTimeMillis()
                synchronized(poolLock) {
                    while (reusablePool.isNotEmpty()) {
                        val c = reusablePool.pollLast() ?: break
                        val remBudget = safeConnBudget - c.bytesUsed
                        if (now - c.lastUsedMs < 3200L &&
                            now - c.createdMs < 9000L &&
                            c.reqCount < 20 &&
                            remBudget >= txBytes + 3000
                        ) {
                            picked = c
                            break
                        } else {
                            toClose.add(c)
                        }
                    }
                }
                for (c in toClose) runCatching { c.socket.close() }
                return picked
            }

            fun popPrewarm(): HydraConn? {
                val toClose = ArrayList<HydraConn>()
                var picked: HydraConn? = null
                val now = System.currentTimeMillis()
                synchronized(poolLock) {
                    while (prewarmPool.isNotEmpty()) {
                        val c = prewarmPool.pollLast() ?: break
                        if (now - c.createdMs < 2800L) {
                            picked = c
                            break
                        } else {
                            toClose.add(c)
                        }
                    }
                }
                for (c in toClose) runCatching { c.socket.close() }
                synchronized(prewarmWake) { prewarmWake.notifyAll() }
                return picked
            }

            fun probeClockOffset(offsetSecs: Long): Boolean {
                if (stopFlag.get()) return false
                var probeConn: HydraConn? = null
                return try {
                    probeConn = popPrewarm() ?: dialer.open()
                    val prng = SecureRandom()
                    executeMicroflow(
                        conn = probeConn,
                        target = target,
                        kb = kb,
                        sessionId = sessionId,
                        txPackets = emptyList(),
                        rxBudget = 2400,
                        waitMs = 0,
                        requestKeepAlive = false,
                        rng = prng,
                        clockOffsetSecs = offsetSecs,
                    )
                    true
                } catch (_: Throwable) {
                    false
                } finally {
                    probeConn?.let { runCatching { it.socket.close() } }
                }
            }

            fun syncClockOffsetIfNeeded(err: HydraHttpStatusException): Boolean {
                if (err.statusCode != 404 && err.statusCode != 403) return false
                if (stopFlag.get()) return false
                synchronized(clockSyncLock) {
                    val nowMs = System.currentTimeMillis()
                    // Another worker just synced the clock — retry immediately with updated offset
                    if (nowMs - lastClockSyncSuccessMs < 4000L) {
                        return true
                    }
                    // Avoid hammering server if keybook truly mismatches
                    if (nowMs - lastClockSyncFailMs < 12000L) {
                        return false
                    }

                    // 1. Fast 1-RTT sync via HTTP Date header if server/CDN provided it
                    val srvDate = err.serverDateEpochSecs
                    if (srvDate != null) {
                        val candOffset = srvDate - (System.currentTimeMillis() / 1000L)
                        if (probeClockOffset(candOffset)) {
                            clockOffsetSecs.set(candOffset)
                            lastClockSyncSuccessMs = System.currentTimeMillis()
                            logFn("[Hydra Android] Автосинхронизация часов по HTTP Date (сдвиг ${formatSignedSecs(candOffset)}с к серверу)")
                            return true
                        }
                    }

                    // 2. Fallback parallel time-slot sweep (works with existing VPS daemons without Date header)
                    val probeExec = Executors.newFixedThreadPool(4) { r ->
                        Thread(r, "nv-hydra-clk-$localWgPort").apply { isDaemon = true }
                    }
                    try {
                        // If we previously had a non-zero offset and system clock was corrected, test 0 first
                        if (clockOffsetSecs.get() != 0L && probeClockOffset(0L)) {
                            clockOffsetSecs.set(0L)
                            lastClockSyncSuccessMs = System.currentTimeMillis()
                            logFn("[Hydra Android] Системные часы синхронизированы (сдвиг сброшен в 0с)")
                            return true
                        }

                        var hitSlot: Int? = null
                        for (batchSlots in CLOCK_SWEEP_BATCHES) {
                            if (stopFlag.get()) break
                            val found = AtomicReference<Int?>(null)
                            val latch = CountDownLatch(batchSlots.size)
                            for (slotDelta in batchSlots) {
                                probeExec.execute {
                                    try {
                                        if (found.get() == null && !stopFlag.get()) {
                                            if (probeClockOffset(slotDelta.toLong() * HYDRA_TIME_SLOT_SECS)) {
                                                found.compareAndSet(null, slotDelta)
                                            }
                                        }
                                    } finally {
                                        latch.countDown()
                                    }
                                }
                            }
                            latch.await(4500L, TimeUnit.MILLISECONDS)
                            val f = found.get()
                            if (f != null) {
                                hitSlot = f
                                break
                            }
                        }

                        if (hitSlot != null) {
                            // Center inside the server's ±1 slot window via 1 parallel pair (-1, +1)
                            val minusOk = AtomicBoolean(false)
                            val plusOk = AtomicBoolean(false)
                            val refineLatch = CountDownLatch(2)
                            probeExec.execute {
                                try {
                                    minusOk.set(probeClockOffset((hitSlot - 1).toLong() * HYDRA_TIME_SLOT_SECS))
                                } finally {
                                    refineLatch.countDown()
                                }
                            }
                            probeExec.execute {
                                try {
                                    plusOk.set(probeClockOffset((hitSlot + 1).toLong() * HYDRA_TIME_SLOT_SECS))
                                } finally {
                                    refineLatch.countDown()
                                }
                            }
                            refineLatch.await(3500L, TimeUnit.MILLISECONDS)

                            val centeredSlot = when {
                                !minusOk.get() && plusOk.get() -> hitSlot + 1
                                minusOk.get() && !plusOk.get() -> hitSlot - 1
                                else -> hitSlot
                            }
                            val newOffsetSecs = centeredSlot.toLong() * HYDRA_TIME_SLOT_SECS
                            clockOffsetSecs.set(newOffsetSecs)
                            lastClockSyncSuccessMs = System.currentTimeMillis()
                            logFn(
                                "[Hydra Android] Обнаружен рассинхрон системных часов (${formatSignedSecs(newOffsetSecs)}с к серверу) — автосинхронизация выполнена!",
                            )
                            return true
                        }
                    } finally {
                        runCatching { probeExec.shutdownNow() }
                    }

                    lastClockSyncFailMs = System.currentTimeMillis()
                    logFn(
                        "[Hydra Android] Авторизация отклонена сервером (HTTP ${err.statusCode}): проверьте совпадение ключа .nvkey с сервером или системное время устройства.",
                    )
                    return false
                }
            }

            // 1. Local UDP reader (WireGuard/libbox -> TX queue)
            val udpReader = Thread({
                val buf = ByteArray(4096)
                val pkt = DatagramPacket(buf, buf.size)
                while (!stopFlag.get()) {
                    try {
                        pkt.length = buf.size
                        localSock.receive(pkt)
                        if (pkt.length <= 0) continue
                        val peerAddr = pkt.socketAddress as? InetSocketAddress
                        if (peerAddr != null) {
                            lastLocalPeer.set(peerAddr)
                        }
                        lastActivityMs.set(System.currentTimeMillis())
                        val copy = buf.copyOfRange(0, pkt.length)
                        synchronized(txLock) {
                            if (txQueue.size >= 512) {
                                txQueue.pollFirst()
                            }
                            txQueue.addLast(copy)
                            txLock.notifyAll()
                        }
                    } catch (_: SocketTimeoutException) {
                        // loop
                    } catch (_: Throwable) {
                        if (stopFlag.get()) break
                    }
                }
            }, "nv-hydra-udp-$localWgPort").apply { isDaemon = true }
            threads.add(udpReader)

            // 2. Concurrent adaptive TLS pre-warmer & stale trimmer
            val prewarmer = Thread({
                val maxParallel = 5
                while (!stopFlag.get()) {
                    try {
                        val now = System.currentTimeMillis()
                        val stale = ArrayList<HydraConn>()
                        var curQ = 0
                        synchronized(poolLock) {
                            while (prewarmPool.isNotEmpty()) {
                                val front = prewarmPool.peekFirst() ?: break
                                if (now - front.createdMs >= 2700L) {
                                    stale.add(prewarmPool.pollFirst()!!)
                                } else {
                                    break
                                }
                            }
                            while (reusablePool.isNotEmpty()) {
                                val front = reusablePool.peekFirst() ?: break
                                if (now - front.lastUsedMs >= 3200L || now - front.createdMs >= 9000L) {
                                    stale.add(reusablePool.pollFirst()!!)
                                } else {
                                    break
                                }
                            }
                            curQ = prewarmPool.size
                        }
                        for (c in stale) runCatching { c.socket.close() }

                        val actMs = lastActivityMs.get()
                        val isActive = actMs > 0L && (now - actMs) < 8000L
                        val desiredCap = if (isActive) maxPoolCap else minOf(3, maxPoolCap)

                        val curFly = prewarmInFlight.get()
                        val deficit = (desiredCap - (curQ + curFly)).coerceAtLeast(0)
                        val canSpawn = minOf((maxParallel - curFly).coerceAtLeast(0), deficit)

                        for (i in 0 until canSpawn) {
                            if (stopFlag.get()) break
                            prewarmInFlight.incrementAndGet()
                            dialExecutor.execute {
                                var opened: HydraConn? = null
                                try {
                                    if (!stopFlag.get()) {
                                        opened = dialer.open()
                                        var accepted = false
                                        synchronized(poolLock) {
                                            if (!stopFlag.get() && prewarmPool.size < maxPoolCap + 2) {
                                                prewarmPool.addLast(opened)
                                                accepted = true
                                            }
                                        }
                                        if (accepted) {
                                            opened = null
                                        }
                                    }
                                } catch (_: Throwable) {
                                    // dial failed, handled quietly
                                } finally {
                                    opened?.let { runCatching { it.socket.close() } }
                                    prewarmInFlight.decrementAndGet()
                                    synchronized(prewarmWake) { prewarmWake.notifyAll() }
                                }
                            }
                        }

                        synchronized(prewarmWake) {
                            if (!stopFlag.get()) {
                                prewarmWake.wait(250L)
                            }
                        }
                    } catch (_: InterruptedException) {
                        if (stopFlag.get()) break
                    } catch (_: Throwable) {
                        if (stopFlag.get()) break
                        runCatching { Thread.sleep(250) }
                    }
                }

                runCatching { dialExecutor.shutdownNow() }
                val rem = ArrayList<HydraConn>()
                synchronized(poolLock) {
                    while (prewarmPool.isNotEmpty()) rem.add(prewarmPool.pollFirst()!!)
                    while (reusablePool.isNotEmpty()) rem.add(reusablePool.pollFirst()!!)
                }
                for (c in rem) runCatching { c.socket.close() }
            }, "nv-hydra-warm-$localWgPort").apply { isDaemon = true }
            threads.add(prewarmer)

            // 3. Micro-flow worker threads (worker 0 is continuous active poller; 1..N handle TX & bursts)
            for (workerIdx in 0 until poolSize) {
                val w = Thread({
                    val wrng = SecureRandom()
                    var consecErrs = 0
                    var workerLastAct = System.currentTimeMillis()
                    while (!stopFlag.get()) {
                        try {
                            val hasTx = synchronized(txLock) {
                                if (txQueue.isEmpty()) {
                                    if (workerIdx == 0) {
                                        if (System.currentTimeMillis() - workerLastAct >= 12000L) {
                                            txLock.wait(25L)
                                        }
                                    } else {
                                        txLock.wait(350L)
                                    }
                                }
                                txQueue.isNotEmpty()
                            }
                            if (stopFlag.get()) break

                            val isBurst = burstSignal.getAndSet(0L) > 0L
                            if (!hasTx && workerIdx > 0 && !isBurst) {
                                continue
                            }

                            val txCap = maxOf((maxChunkBytes * 7) / 10, 2048)
                            val batch = ArrayList<ByteArray>(16)
                            var txBytes = 0
                            synchronized(txLock) {
                                while (txQueue.isNotEmpty() && batch.size < 32) {
                                    val front = txQueue.peekFirst() ?: break
                                    val need = front.size + 2
                                    if (batch.isNotEmpty() && txBytes + need > txCap) break
                                    txQueue.pollFirst()
                                    txBytes += need
                                    batch.add(front)
                                }
                                if (txQueue.isNotEmpty()) {
                                    txLock.notify()
                                }
                            }

                            val peer = lastLocalPeer.get()
                            if (batch.isEmpty() && peer == null) {
                                if (workerIdx == 0) {
                                    Thread.sleep(25L)
                                }
                                continue
                            }

                            val safeConnBudget = minOf(maxChunkBytes, 11 * 1024)
                            val preferFreshForBulk = txBytes > 2400

                            var conn = if (!preferFreshForBulk) popReusable(txBytes, safeConnBudget) else null
                            var usedReusedOrPrewarm = conn != null
                            if (conn == null) {
                                conn = popPrewarm()
                                if (conn != null) {
                                    usedReusedOrPrewarm = true
                                }
                            }
                            if (conn == null) {
                                conn = dialer.open()
                            }

                            val remConn = (safeConnBudget - conn.bytesUsed).coerceAtLeast(0)
                            val rxBudget = if (txBytes > 0) {
                                minOf(maxOf(maxChunkBytes - txBytes, 2400), maxOf(remConn, 2800)).coerceAtLeast(2400)
                            } else {
                                minOf(maxChunkBytes, maxOf(remConn, 2800))
                            }
                            val waitMs = when {
                                batch.isNotEmpty() -> 120
                                workerIdx == 0 -> 220
                                else -> 20
                            }
                            val wantKa = !preferFreshForBulk &&
                                (conn.reqCount + 1 < 20) &&
                                (conn.bytesUsed + txBytes + 3400 < safeConnBudget) &&
                                (System.currentTimeMillis() - conn.createdMs < 8000L)

                            var res: MicroflowResult? = null
                            var lastErr: Throwable? = null
                            var activeConn = conn
                            try {
                                try {
                                    res = executeMicroflow(
                                        activeConn,
                                        target,
                                        kb,
                                        sessionId,
                                        batch,
                                        rxBudget,
                                        waitMs,
                                        wantKa,
                                        wrng,
                                        clockOffsetSecs.get(),
                                    )
                                } catch (firstErr: Throwable) {
                                    runCatching { activeConn.socket.close() }
                                    val httpErr = firstErr as? HydraHttpStatusException
                                    if (httpErr != null && (httpErr.statusCode == 404 || httpErr.statusCode == 403)) {
                                        if (!stopFlag.get() && syncClockOffsetIfNeeded(httpErr)) {
                                            activeConn = popPrewarm() ?: dialer.open()
                                            try {
                                                res = executeMicroflow(
                                                    activeConn,
                                                    target,
                                                    kb,
                                                    sessionId,
                                                    batch,
                                                    rxBudget,
                                                    waitMs,
                                                    !preferFreshForBulk,
                                                    wrng,
                                                    clockOffsetSecs.get(),
                                                )
                                            } catch (retryErr: Throwable) {
                                                runCatching { activeConn.socket.close() }
                                                throw retryErr
                                            }
                                        } else {
                                            throw firstErr
                                        }
                                    } else if (usedReusedOrPrewarm && !stopFlag.get()) {
                                        activeConn = popPrewarm() ?: dialer.open()
                                        try {
                                            res = executeMicroflow(
                                                activeConn,
                                                target,
                                                kb,
                                                sessionId,
                                                batch,
                                                rxBudget,
                                                waitMs,
                                                !preferFreshForBulk,
                                                wrng,
                                                clockOffsetSecs.get(),
                                            )
                                        } catch (retryErr: Throwable) {
                                            runCatching { activeConn.socket.close() }
                                            val retryHttp = retryErr as? HydraHttpStatusException
                                            if (retryHttp != null &&
                                                (retryHttp.statusCode == 404 || retryHttp.statusCode == 403) &&
                                                !stopFlag.get() &&
                                                syncClockOffsetIfNeeded(retryHttp)
                                            ) {
                                                activeConn = popPrewarm() ?: dialer.open()
                                                try {
                                                    res = executeMicroflow(
                                                        activeConn,
                                                        target,
                                                        kb,
                                                        sessionId,
                                                        batch,
                                                        rxBudget,
                                                        waitMs,
                                                        !preferFreshForBulk,
                                                        wrng,
                                                        clockOffsetSecs.get(),
                                                    )
                                                } catch (retryErr2: Throwable) {
                                                    runCatching { activeConn.socket.close() }
                                                    throw retryErr2
                                                }
                                            } else {
                                                throw retryErr
                                            }
                                        }
                                    } else {
                                        throw firstErr
                                    }
                                }
                            } catch (e: Throwable) {
                                lastErr = e
                            }

                            if (res == null) {
                                runCatching { activeConn.socket.close() }
                                if (batch.isNotEmpty()) {
                                    synchronized(txLock) {
                                        for (idx in batch.indices.reversed()) {
                                            if (txQueue.size < 512) {
                                                txQueue.addFirst(batch[idx])
                                            }
                                        }
                                    }
                                }
                                throw lastErr ?: IllegalStateException("Hydra microflow failed")
                            }
                            val okRes = res

                            consecErrs = 0
                            val flows = mfCompleted.incrementAndGet()
                            val now = System.currentTimeMillis()
                            if (batch.isNotEmpty() || okRes.rxPackets.isNotEmpty()) {
                                workerLastAct = now
                                lastActivityMs.set(now)
                            }

                            // Return still-fresh Keep-Alive TLS stream to Tier-1 pool for 0ms next RTT
                            var returnedToPool = false
                            if (okRes.canReuse &&
                                activeConn.reqCount < 20 &&
                                activeConn.bytesUsed + 3200 < safeConnBudget &&
                                (now - activeConn.createdMs) < 8000L
                            ) {
                                synchronized(poolLock) {
                                    if (!stopFlag.get() && reusablePool.size < poolSize) {
                                        reusablePool.addLast(activeConn)
                                        returnedToPool = true
                                    }
                                }
                            }
                            if (!returnedToPool) {
                                runCatching { activeConn.socket.close() }
                            }

                            val dstPeer = lastLocalPeer.get()
                            if (dstPeer != null && okRes.rxPackets.isNotEmpty()) {
                                for (rxPkt in okRes.rxPackets) {
                                    runCatching {
                                        localSock.send(DatagramPacket(rxPkt, rxPkt.size, dstPeer))
                                    }
                                }
                            }

                            if (okRes.hasMore) {
                                burstSignal.incrementAndGet()
                                synchronized(txLock) { txLock.notifyAll() }
                            }

                            if (flows == 1L || flows % 10L == 0L || okRes.rxPackets.isNotEmpty()) {
                                holder.lastSummary = "Hydra TLS 1.3 • [%03d·%03d·%03d] • ≤%dKB • %d потоков".format(
                                    okRes.r1, okRes.r2, okRes.r3, maxChunkBytes / 1024, flows,
                                )
                            }
                            if (flows == 1L) {
                                logFn(
                                    "[Hydra Android] Первый TLS 1.3 микро-поток завершён (роторы [%03d·%03d·%03d], RX=${okRes.rxPackets.size} пак.)".format(
                                        okRes.r1, okRes.r2, okRes.r3,
                                    ),
                                )
                            }
                        } catch (_: InterruptedException) {
                            if (stopFlag.get()) break
                        } catch (e: Throwable) {
                            if (stopFlag.get()) break
                            consecErrs = (consecErrs + 1).coerceAtMost(8)
                            val errs = mfErrors.incrementAndGet()
                            if (errs == 1L || errs % 15L == 0L) {
                                logFn("[Hydra Android] Ошибка микро-потока: ${e.message ?: e.javaClass.simpleName}")
                            }
                            runCatching { Thread.sleep((120L * consecErrs).coerceAtMost(900L)) }
                        }
                    }
                }, "nv-hydra-w$workerIdx-$localWgPort").apply { isDaemon = true }
                threads.add(w)
            }

            holder = HydraClientTunnel(
                localWgPort = localWgPort,
                localSock = localSock,
                stopFlag = stopFlag,
                threads = threads,
                onStop = { dialer.close() },
            )

            logFn(
                "[Hydra Android] TLS 1.3 микро-шлюз 127.0.0.1:$localWgPort -> ${target.address.hostAddress}:${target.port} (SNI=${if (target.forceSni) target.tlsSni else "auto"}, chunk<=${maxChunkBytes}B, pool=$poolSize, sid=${java.lang.Long.toHexString(sessionId)})",
            )
            for (t in threads) {
                t.start()
            }
            return holder
        }
    }
}
