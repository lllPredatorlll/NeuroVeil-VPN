package com.neuroveil.vpn2

import android.util.Base64
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.ArrayDeque
import java.util.Arrays
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Native Android Enigma v1 Rotor UDP Gateway running inside the :vpn service process.
 * Wire-compatible byte-for-byte with Rust client (`enigma.rs`) and VPS daemon (`enigma_srv.c`).
 */
class EnigmaClientTunnel private constructor(
    val localWgPort: Int,
    private val localSock: DatagramSocket,
    private val remoteSock: DatagramSocket,
    private val stopFlag: AtomicBoolean,
    private val localThread: Thread,
    private val remoteThread: Thread,
) {
    @Volatile
    var lastRotorSummary: String? = null
        private set

    fun stop() {
        if (!stopFlag.compareAndSet(false, true)) return
        runCatching { localSock.close() }
        runCatching { remoteSock.close() }
        runCatching { localThread.interrupt() }
        runCatching { remoteThread.interrupt() }
    }

    companion object {
        private val KEYBOOK_MAGIC = "NVENIGMA_KEY_V1\u0000".toByteArray(Charsets.US_ASCII)
        const val KEYBOOK_LEN = 16384
        private const val MASTER_KEY_OFFSET = 16
        private const val HINT_KEY_OFFSET = 48
        private const val ROTORS_OFFSET = 80
        private const val ROTOR_SIZE = 32
        private const val CORPUS_OFFSET = 8272
        private const val CORPUS_LEN = 8112
        private const val TIME_SLOT_SECS = 30L
        const val WIRE_HEADER_LEN = 24
        const val TAG_LEN = 16

        const val MIMIC_AUTO = 255
        const val MIMIC_QUIC = 0
        const val MIMIC_STUN = 1
        const val MIMIC_DTLS = 2
        const val MIMIC_DNS = 3

        fun parseMimicMode(raw: String?): Int {
            return when (raw?.trim()?.lowercase()) {
                "quic" -> MIMIC_QUIC
                "stun" -> MIMIC_STUN
                "dtls" -> MIMIC_DTLS
                "dns" -> MIMIC_DNS
                else -> MIMIC_AUTO
            }
        }

        fun mimicLabel(modeByte: Int): String = when (modeByte and 3) {
            0 -> "QUIC"
            1 -> "STUN"
            2 -> "DTLS"
            else -> "DNS"
        }

        class Keybook(val raw: ByteArray) {
            init {
                require(raw.size == KEYBOOK_LEN) {
                    "Некорректный размер ключа .nvkey: ${raw.size} байт (ожидается $KEYBOOK_LEN)"
                }
                for (i in 0 until 16) {
                    require(raw[i] == KEYBOOK_MAGIC[i]) {
                        "Неверный заголовок ключа .nvkey (ожидается NVENIGMA_KEY_V1)"
                    }
                }
            }

            val masterKey: ByteArray = raw.copyOfRange(MASTER_KEY_OFFSET, MASTER_KEY_OFFSET + 32)
            val hintKey: ByteArray = raw.copyOfRange(HINT_KEY_OFFSET, HINT_KEY_OFFSET + 32)

            fun rotor(idx: Int): ByteArray {
                val start = ROTORS_OFFSET + (idx and 0xFF) * ROTOR_SIZE
                return raw.copyOfRange(start, start + ROTOR_SIZE)
            }

            fun copyCorpus(startOffset: Int, dst: ByteArray, dstOffset: Int, len: Int) {
                if (len <= 0) return
                var idx = ((startOffset % CORPUS_LEN) + CORPUS_LEN) % CORPUS_LEN
                for (i in 0 until len) {
                    dst[dstOffset + i] = raw[CORPUS_OFFSET + idx]
                    idx++
                    if (idx >= CORPUS_LEN) idx = 0
                }
            }

            companion object {
                fun fromBase64(b64: String): Keybook {
                    val cleaned = b64.filterNot { it.isWhitespace() }
                    val decoded = try {
                        Base64.decode(cleaned, Base64.DEFAULT)
                    } catch (_: Throwable) {
                        java.util.Base64.getDecoder().decode(cleaned)
                    }
                    return Keybook(decoded)
                }
            }
        }

        data class HandshakeMeta(
            val r1: Int,
            val r2: Int,
            val r3: Int,
            val mimicMode: Int,
            val wireLen: Int,
            val swapped: Boolean,
        )

        data class SealedHandshake(
            val wire: ByteArray,
            val dataKey: ByteArray,
            val meta: HandshakeMeta,
        )

        data class OpenedHandshake(
            val wgPkt: ByteArray,
            val sessionId: Int,
            val salt: ByteArray,
            val dataKey: ByteArray,
        )

        data class OpenedData(
            val wgPkt: ByteArray,
            val sessionId: Int,
            val seq: Long,
        )

        private class ReplayCache(private val capacity: Int) {
            private val seen = ArrayDeque<Pair<ByteArray, Long>>(capacity)

            fun checkAndInsert(salt: ByteArray, nowSecs: Long): Boolean {
                while (seen.isNotEmpty()) {
                    val first = seen.peekFirst() ?: break
                    if (nowSecs - first.second > 120L) {
                        seen.removeFirst()
                    } else {
                        break
                    }
                }
                for (entry in seen) {
                    if (entry.first.contentEquals(salt)) return false
                }
                if (seen.size >= capacity) {
                    seen.removeFirst()
                }
                seen.addLast(salt.copyOf() to nowSecs)
                return true
            }
        }

        internal fun hmacSha256(key: ByteArray, vararg parts: ByteArray): ByteArray {
            val mac = Mac.getInstance("HmacSHA256")
            mac.init(SecretKeySpec(key, "HmacSHA256"))
            for (p in parts) {
                mac.update(p)
            }
            return mac.doFinal()
        }

        private fun intToBe(v: Int): ByteArray = byteArrayOf(
            ((v ushr 24) and 0xFF).toByte(),
            ((v ushr 16) and 0xFF).toByte(),
            ((v ushr 8) and 0xFF).toByte(),
            (v and 0xFF).toByte(),
        )

        internal fun longToBe(v: Long): ByteArray = byteArrayOf(
            ((v ushr 56) and 0xFF).toByte(),
            ((v ushr 48) and 0xFF).toByte(),
            ((v ushr 40) and 0xFF).toByte(),
            ((v ushr 32) and 0xFF).toByte(),
            ((v ushr 24) and 0xFF).toByte(),
            ((v ushr 16) and 0xFF).toByte(),
            ((v ushr 8) and 0xFF).toByte(),
            (v and 0xFF).toByte(),
        )

        private fun beToInt(b: ByteArray, off: Int): Int =
            ((b[off].toInt() and 0xFF) shl 24) or
                ((b[off + 1].toInt() and 0xFF) shl 16) or
                ((b[off + 2].toInt() and 0xFF) shl 8) or
                (b[off + 3].toInt() and 0xFF)

        private fun beToLong(b: ByteArray, off: Int): Long =
            ((b[off].toLong() and 0xFFL) shl 56) or
                ((b[off + 1].toLong() and 0xFFL) shl 48) or
                ((b[off + 2].toLong() and 0xFFL) shl 40) or
                ((b[off + 3].toLong() and 0xFFL) shl 32) or
                ((b[off + 4].toLong() and 0xFFL) shl 24) or
                ((b[off + 5].toLong() and 0xFFL) shl 16) or
                ((b[off + 6].toLong() and 0xFFL) shl 8) or
                (b[off + 7].toLong() and 0xFFL)

        private fun buildMimicHeader(mode: Int, r: ByteArray, approxBodyLen: Int): ByteArray {
            val len16 = approxBodyLen.coerceIn(0, 65535)
            val hi = ((len16 ushr 8) and 0xFF).toByte()
            val lo = (len16 and 0xFF).toByte()
            return when (mode and 3) {
                0 -> byteArrayOf(
                    (0xC0 or (r[0].toInt() and 0x3F)).toByte(),
                    0x00, 0x00, 0x00, 0x01, 0x08,
                    r[1], r[2], r[3], r[4], r[5], r[6],
                )
                1 -> byteArrayOf(
                    0x00, 0x01, hi, lo,
                    0x21, 0x12, 0xA4.toByte(), 0x42,
                    r[0], r[1], r[2], r[3],
                )
                2 -> byteArrayOf(
                    0x17, 0xFE.toByte(), 0xFD.toByte(), 0x00, 0x01,
                    r[0], r[1], r[2], r[3], r[4], hi, lo,
                )
                else -> byteArrayOf(
                    r[0], r[1], 0x01, 0x00, 0x00, 0x01,
                    0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                )
            }
        }

        private fun computeSaltMask(hintKey: ByteArray, mimic: ByteArray): ByteArray {
            val md = MessageDigest.getInstance("SHA-256")
            md.update(hintKey, 0, 32)
            md.update(mimic, 0, 12)
            return md.digest().copyOfRange(0, 12)
        }

        private val ROT_LABEL = "ENIGMA_V1_ROT".toByteArray(Charsets.US_ASCII)
        private val DATA_LABEL = "ENIGMA_V1_DATA".toByteArray(Charsets.US_ASCII)

        fun deriveDataKey(kb: Keybook, r1: Int, r2: Int, r3: Int, sessionId: Int): ByteArray {
            return hmacSha256(
                kb.masterKey,
                DATA_LABEL,
                kb.rotor(r1),
                kb.rotor(r2),
                kb.rotor(r3),
                intToBe(sessionId),
            )
        }

        private data class RotorDerive(
            val rotHash: ByteArray,
            val r1: Int,
            val r2: Int,
            val r3: Int,
            val hsKey: ByteArray,
        )

        private fun deriveRotorAndHsKey(kb: Keybook, slot: Long, salt: ByteArray): RotorDerive {
            val slotBe = longToBe(slot)
            val rotHash = hmacSha256(kb.masterKey, ROT_LABEL, slotBe, salt)
            val r1 = rotHash[0].toInt() and 0xFF
            val r2 = rotHash[1].toInt() and 0xFF
            val r3 = rotHash[2].toInt() and 0xFF
            val hsKey = hmacSha256(
                kb.masterKey,
                kb.rotor(r1),
                kb.rotor(r2),
                kb.rotor(r3),
                slotBe,
                salt,
            )
            return RotorDerive(rotHash, r1, r2, r3, hsKey)
        }

        // Fast native JCA ChaCha20-Poly1305 on Android 9+ (API 28+), with pure-Kotlin RFC 8439 fallback for API 24-27.
        @Volatile
        private var jcaChaChaAvailable: Boolean? = null

        private fun hasJcaChaCha(): Boolean {
            jcaChaChaAvailable?.let { return it }
            val ok = try {
                val c = Cipher.getInstance("ChaCha20-Poly1305")
                c.init(
                    Cipher.ENCRYPT_MODE,
                    SecretKeySpec(ByteArray(32), "ChaCha20"),
                    IvParameterSpec(ByteArray(12)),
                )
                c.updateAAD(ByteArray(4))
                c.doFinal(ByteArray(4)).size == 20
            } catch (_: Throwable) {
                false
            }
            jcaChaChaAvailable = ok
            return ok
        }

        internal fun aeadSeal(key: ByteArray, nonce: ByteArray, aad: ByteArray, plain: ByteArray): ByteArray {
            if (hasJcaChaCha()) {
                val cipher = Cipher.getInstance("ChaCha20-Poly1305")
                cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "ChaCha20"), IvParameterSpec(nonce))
                cipher.updateAAD(aad)
                return cipher.doFinal(plain)
            }
            return PureChaCha20Poly1305.seal(key, nonce, aad, plain)
        }

        internal fun aeadOpen(key: ByteArray, nonce: ByteArray, aad: ByteArray, cipherWithTag: ByteArray): ByteArray? {
            if (cipherWithTag.size < TAG_LEN) return null
            return if (hasJcaChaCha()) {
                try {
                    val cipher = Cipher.getInstance("ChaCha20-Poly1305")
                    cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "ChaCha20"), IvParameterSpec(nonce))
                    cipher.updateAAD(aad)
                    cipher.doFinal(cipherWithTag)
                } catch (_: Throwable) {
                    null
                }
            } else {
                PureChaCha20Poly1305.open(key, nonce, aad, cipherWithTag)
            }
        }

        fun sealHandshakeWithSalt(
            kb: Keybook,
            wgPkt: ByteArray,
            sessionId: Int,
            rand8: ByteArray,
            nowSecs: Long,
            mimicPref: Int,
        ): SealedHandshake {
            require(wgPkt.size in 4..2048) { "Invalid inner handshake packet length" }
            val salt = ByteArray(12)
            System.arraycopy(intToBe(sessionId), 0, salt, 0, 4)
            System.arraycopy(rand8, 0, salt, 4, 8)

            val slot = nowSecs / TIME_SLOT_SECS
            val rd = deriveRotorAndHsKey(kb, slot, salt)
            val dataKey = deriveDataKey(kb, rd.r1, rd.r2, rd.r3, sessionId)

            val rotHash = rd.rotHash
            val swapFlag = (rotHash[4].toInt() and 1) != 0
            val prePadLen = (rotHash[5].toInt() and 0xFF) % 96
            val midPadLen = (rotHash[6].toInt() and 0xFF) % 96
            val postPadLen = 16 + ((rotHash[7].toInt() and 0xFF) % 140)
            val splitPos = if (wgPkt.size >= 32) {
                16 + ((rotHash[3].toInt() and 0xFF) % (wgPkt.size - 31))
            } else {
                wgPkt.size / 2
            }
            val aLen = splitPos
            val bLen = wgPkt.size - splitPos

            val innerLen = 7 + prePadLen + wgPkt.size + midPadLen + postPadLen
            val totalApprox = 12 + innerLen + TAG_LEN

            val mimicMode = if (mimicPref == MIMIC_AUTO) (rotHash[11].toInt() and 3) else (mimicPref and 3)
            val mimic = buildMimicHeader(mimicMode, rand8, totalApprox)
            val mask = computeSaltMask(kb.hintKey, mimic)

            val hdr = ByteArray(WIRE_HEADER_LEN)
            System.arraycopy(mimic, 0, hdr, 0, 12)
            for (i in 0 until 12) {
                hdr[12 + i] = (salt[i].toInt() xor mask[i].toInt()).toByte()
            }

            val body = ByteArray(innerLen)
            var pos = 0
            body[pos++] = ((if (swapFlag) 1 else 0) or (rotHash[8].toInt() and 0xFE)).toByte()
            body[pos++] = (prePadLen and 0xFF).toByte()
            body[pos++] = (midPadLen and 0xFF).toByte()
            body[pos++] = ((aLen ushr 8) and 0xFF).toByte()
            body[pos++] = (aLen and 0xFF).toByte()
            body[pos++] = ((bLen ushr 8) and 0xFF).toByte()
            body[pos++] = (bLen and 0xFF).toByte()

            val c0 = ((rotHash[9].toInt() and 0xFF) shl 8) or (rotHash[10].toInt() and 0xFF)
            if (prePadLen > 0) {
                kb.copyCorpus(c0, body, pos, prePadLen)
                pos += prePadLen
            }
            if (swapFlag) {
                System.arraycopy(wgPkt, splitPos, body, pos, bLen)
                pos += bLen
            } else {
                System.arraycopy(wgPkt, 0, body, pos, aLen)
                pos += aLen
            }
            if (midPadLen > 0) {
                kb.copyCorpus(c0 + 137, body, pos, midPadLen)
                pos += midPadLen
            }
            if (swapFlag) {
                System.arraycopy(wgPkt, 0, body, pos, aLen)
                pos += aLen
            } else {
                System.arraycopy(wgPkt, splitPos, body, pos, bLen)
                pos += bLen
            }
            if (postPadLen > 0) {
                kb.copyCorpus(c0 + 509, body, pos, postPadLen)
            }

            val sealed = aeadSeal(rd.hsKey, salt, hdr, body)
            val out = ByteArray(WIRE_HEADER_LEN + sealed.size)
            System.arraycopy(hdr, 0, out, 0, WIRE_HEADER_LEN)
            System.arraycopy(sealed, 0, out, WIRE_HEADER_LEN, sealed.size)

            return SealedHandshake(
                wire = out,
                dataKey = dataKey,
                meta = HandshakeMeta(
                    r1 = rd.r1,
                    r2 = rd.r2,
                    r3 = rd.r3,
                    mimicMode = mimicMode,
                    wireLen = out.size,
                    swapped = swapFlag,
                ),
            )
        }

        fun openHandshake(kb: Keybook, wirePkt: ByteArray, wireLen: Int, nowSecs: Long): OpenedHandshake? {
            if (wireLen < WIRE_HEADER_LEN + 7 + TAG_LEN) return null
            val hdr = wirePkt.copyOfRange(0, WIRE_HEADER_LEN)
            val mimic = hdr.copyOfRange(0, 12)
            val mask = computeSaltMask(kb.hintKey, mimic)
            val salt = ByteArray(12)
            for (i in 0 until 12) {
                salt[i] = (hdr[12 + i].toInt() xor mask[i].toInt()).toByte()
            }
            val sessionId = beToInt(salt, 0)
            val curSlot = nowSecs / TIME_SLOT_SECS
            val slots = longArrayOf(curSlot, maxOf(0L, curSlot - 1L), curSlot + 1L)
            val cipherBuf = wirePkt.copyOfRange(WIRE_HEADER_LEN, wireLen)

            for (slot in slots) {
                val rd = deriveRotorAndHsKey(kb, slot, salt)
                val plain = aeadOpen(rd.hsKey, salt, hdr, cipherBuf) ?: continue
                if (plain.size < 7) return null
                val swapped = (plain[0].toInt() and 1) != 0
                val preLen = plain[1].toInt() and 0xFF
                val midLen = plain[2].toInt() and 0xFF
                val aLen = ((plain[3].toInt() and 0xFF) shl 8) or (plain[4].toInt() and 0xFF)
                val bLen = ((plain[5].toInt() and 0xFF) shl 8) or (plain[6].toInt() and 0xFF)
                val needed = 7 + preLen + aLen + midLen + bLen
                if (plain.size < needed || aLen + bLen == 0 || aLen + bLen > 2048) return null
                val p1Start = 7 + preLen
                val wg = ByteArray(aLen + bLen)
                if (swapped) {
                    val aStart = p1Start + bLen + midLen
                    System.arraycopy(plain, aStart, wg, 0, aLen)
                    System.arraycopy(plain, p1Start, wg, aLen, bLen)
                } else {
                    val bStart = p1Start + aLen + midLen
                    System.arraycopy(plain, p1Start, wg, 0, aLen)
                    System.arraycopy(plain, bStart, wg, aLen, bLen)
                }
                val dataKey = deriveDataKey(kb, rd.r1, rd.r2, rd.r3, sessionId)
                return OpenedHandshake(wg, sessionId, salt, dataKey)
            }
            return null
        }

        fun sealDataPacket(
            kb: Keybook,
            dataKey: ByteArray,
            sessionId: Int,
            seq: Long,
            wgPkt: ByteArray,
            wgLen: Int,
            mimicPref: Int,
        ): ByteArray? {
            if (wgLen <= 0 || wgLen > 2048) return null
            val salt = ByteArray(12)
            System.arraycopy(intToBe(sessionId), 0, salt, 0, 4)
            System.arraycopy(longToBe(seq), 0, salt, 4, 8)

            val rotorIdx = ((seq.toInt() and 0xFF) xor (sessionId and 0xFF)) and 0xFF
            val rotByte = kb.rotor(rotorIdx)[((seq ushr 8).toInt() and 31)].toInt() and 0xFF
            val padLen = when {
                wgLen <= 128 -> 24 + (rotByte % 120)
                wgLen <= 1100 -> 8 + (rotByte % 32)
                else -> rotByte % 12
            }

            val mimicMode = if (mimicPref == MIMIC_AUTO) ((rotByte ushr 2) and 3) else (mimicPref and 3)
            val approxLen = 12 + 2 + wgLen + padLen + TAG_LEN
            val mimicRand = salt.copyOfRange(4, 12)
            val mimic = buildMimicHeader(mimicMode, mimicRand, approxLen)
            val mask = computeSaltMask(kb.hintKey, mimic)

            val hdr = ByteArray(WIRE_HEADER_LEN)
            System.arraycopy(mimic, 0, hdr, 0, 12)
            for (i in 0 until 12) {
                hdr[12 + i] = (salt[i].toInt() xor mask[i].toInt()).toByte()
            }

            val body = ByteArray(2 + wgLen + padLen)
            body[0] = ((wgLen ushr 8) and 0xFF).toByte()
            body[1] = (wgLen and 0xFF).toByte()
            System.arraycopy(wgPkt, 0, body, 2, wgLen)
            if (padLen > 0) {
                val cOff = (((seq and 0x7FFF_FFFFL) * 37L + rotByte.toLong()) % CORPUS_LEN.toLong()).toInt()
                kb.copyCorpus(cOff, body, 2 + wgLen, padLen)
            }

            val sealed = aeadSeal(dataKey, salt, hdr, body)
            val out = ByteArray(WIRE_HEADER_LEN + sealed.size)
            System.arraycopy(hdr, 0, out, 0, WIRE_HEADER_LEN)
            System.arraycopy(sealed, 0, out, WIRE_HEADER_LEN, sealed.size)
            return out
        }

        fun openDataPacket(kb: Keybook, dataKey: ByteArray, wirePkt: ByteArray, wireLen: Int): OpenedData? {
            if (wireLen < WIRE_HEADER_LEN + 2 + TAG_LEN) return null
            val hdr = wirePkt.copyOfRange(0, WIRE_HEADER_LEN)
            val mimic = hdr.copyOfRange(0, 12)
            val mask = computeSaltMask(kb.hintKey, mimic)
            val salt = ByteArray(12)
            for (i in 0 until 12) {
                salt[i] = (hdr[12 + i].toInt() xor mask[i].toInt()).toByte()
            }
            val sessionId = beToInt(salt, 0)
            val seq = beToLong(salt, 4)
            val cipherBuf = wirePkt.copyOfRange(WIRE_HEADER_LEN, wireLen)
            val plain = aeadOpen(dataKey, salt, hdr, cipherBuf) ?: return null
            if (plain.size < 2) return null
            val origLen = ((plain[0].toInt() and 0xFF) shl 8) or (plain[1].toInt() and 0xFF)
            if (origLen == 0 || plain.size < 2 + origLen) return null
            return OpenedData(plain.copyOfRange(2, 2 + origLen), sessionId, seq)
        }

        fun buildDecoyPacket(kb: Keybook, randBytes: ByteArray, mimicPref: Int): ByteArray {
            val bodyLen = 140 + (((randBytes[0].toInt() and 0xFF) * 3) % 420)
            val mode = if (mimicPref == MIMIC_AUTO) (randBytes[1].toInt() and 3) else (mimicPref and 3)
            val r8 = randBytes.copyOfRange(2, 10)
            val mimic = buildMimicHeader(mode, r8, bodyLen)

            val out = ByteArray(bodyLen)
            System.arraycopy(mimic, 0, out, 0, 12)
            val mask = computeSaltMask(kb.hintKey, mimic)
            for (i in 0 until 12) {
                out[12 + i] = (randBytes[(4 + i) % 16].toInt() xor mask[i].toInt()).toByte()
            }
            val corpusOff = ((randBytes[10].toInt() and 0xFF) shl 8) or (randBytes[11].toInt() and 0xFF)
            kb.copyCorpus(corpusOff, out, 24, bodyLen - 24)
            val limit = minOf(56, bodyLen)
            for (i in 24 until limit) {
                val maskByte = ((randBytes[i % 16].toInt() and 0xFF) + i) and 0xFF
                out[i] = (out[i].toInt() xor maskByte).toByte()
            }
            return out
        }

        private fun isWgHandshakePacket(pkt: ByteArray, len: Int): Boolean {
            if (len < 4) return false
            val t = pkt[0].toInt() and 0xFF
            return pkt[1].toInt() == 0 && pkt[2].toInt() == 0 && pkt[3].toInt() == 0 && (t == 1 || t == 2 || t == 3)
        }

        fun start(
            serverHost: String,
            serverPort: Int,
            keybookBase64: String,
            mimicStr: String?,
            protectSocket: (DatagramSocket) -> Boolean,
            logFn: (String) -> Unit,
            excludePort: Int = 0,
        ): EnigmaClientTunnel {
            val kb = Keybook.fromBase64(keybookBase64)
            val mimicMode = parseMimicMode(mimicStr)

            val allAddrs = InetAddress.getAllByName(serverHost.trim())
            val resolvedIp = allAddrs.firstOrNull { it is Inet4Address } ?: allAddrs.firstOrNull()
                ?: throw IllegalStateException("Не удалось разрешить адрес сервера Enigma: $serverHost")
            val targetAddr = InetSocketAddress(resolvedIp, serverPort)

            var localSock = DatagramSocket(InetSocketAddress("127.0.0.1", 0))
            if (excludePort > 0 && localSock.localPort == excludePort) {
                val alt = runCatching { DatagramSocket(InetSocketAddress("127.0.0.1", 0)) }.getOrNull()
                if (alt != null) {
                    runCatching { localSock.close() }
                    localSock = alt
                }
            }
            localSock.soTimeout = 1000
            val localWgPort = localSock.localPort

            val remoteSock = DatagramSocket()
            remoteSock.soTimeout = 1000
            val protectedOk = runCatching { protectSocket(remoteSock) }.getOrDefault(false)
            if (!protectedOk) {
                logFn("[Enigma Android] Предупреждение: VpnService.protect() вернул false (используется exclude приложения/маршрута)")
            }

            val rng = SecureRandom()
            val sidBytes = ByteArray(4)
            rng.nextBytes(sidBytes)
            val sessionId = beToInt(sidBytes, 0)

            val stopFlag = AtomicBoolean(false)
            val seqCounter = AtomicLong(1L)
            val keyLock = Any()
            var curDataKey: ByteArray? = null
            var prevDataKey: ByteArray? = null
            val lastLocalPeer = AtomicReference<InetSocketAddress?>(null)
            val replayCache = ReplayCache(512)
            val handshakesSent = AtomicLong(0L)

            lateinit var holder: EnigmaClientTunnel

            val localThread = Thread({
                val buf = ByteArray(4096)
                val pkt = DatagramPacket(buf, buf.size)
                while (!stopFlag.get()) {
                    try {
                        pkt.length = buf.size
                        localSock.receive(pkt)
                        val n = pkt.length
                        if (n <= 0) continue
                        lastLocalPeer.set(InetSocketAddress(pkt.address, pkt.port))

                        val curKeySnap = synchronized(keyLock) { curDataKey }
                        if (isWgHandshakePacket(buf, n) || curKeySnap == null) {
                            val randDecoy = ByteArray(16)
                            rng.nextBytes(randDecoy)
                            val decoyCount = 1 + ((randDecoy[0].toInt() and 0xFF) % 3)
                            for (dIdx in 0 until decoyCount) {
                                val dRand = ByteArray(16)
                                rng.nextBytes(dRand)
                                val decoy = buildDecoyPacket(kb, dRand, mimicMode)
                                runCatching {
                                    remoteSock.send(DatagramPacket(decoy, decoy.size, targetAddr))
                                }
                                if (dIdx + 1 < decoyCount) {
                                    val jitterMs = 2L + ((dRand[15].toInt() and 0xFF) % 6)
                                    runCatching { Thread.sleep(jitterMs) }
                                }
                            }

                            val rand8 = ByteArray(8)
                            rng.nextBytes(rand8)
                            val nowSecs = System.currentTimeMillis() / 1000L
                            val wgCopy = buf.copyOfRange(0, n)
                            val sealed = runCatching {
                                sealHandshakeWithSalt(kb, wgCopy, sessionId, rand8, nowSecs, mimicMode)
                            }.getOrNull()
                            if (sealed != null) {
                                synchronized(keyLock) {
                                    if ((wgCopy[0].toInt() and 0xFF) == 1 || curDataKey == null) {
                                        prevDataKey = curDataKey
                                        curDataKey = sealed.dataKey
                                    }
                                }
                                runCatching {
                                    remoteSock.send(DatagramPacket(sealed.wire, sealed.wire.size, targetAddr))
                                }
                                val hsNum = handshakesSent.incrementAndGet()
                                val m = sealed.meta
                                holder.lastRotorSummary = String.format(
                                    "Роторы [%03d·%03d·%03d] • %s • %dB%s • +%d decoy",
                                    m.r1, m.r2, m.r3, mimicLabel(m.mimicMode), m.wireLen,
                                    if (m.swapped) "⇄" else "", decoyCount
                                )
                                logFn(
                                    String.format(
                                        "[Enigma Android] Рукопожатие #%d: роторы [%03d·%03d·%03d], мимикрия=%s, %dB, swap=%s, decoy=%d",
                                        hsNum, m.r1, m.r2, m.r3, mimicLabel(m.mimicMode), m.wireLen, m.swapped, decoyCount
                                    )
                                )
                            }
                        } else {
                            val seq = seqCounter.getAndIncrement()
                            val wire = sealDataPacket(kb, curKeySnap, sessionId, seq, buf, n, mimicMode)
                            if (wire != null) {
                                runCatching {
                                    remoteSock.send(DatagramPacket(wire, wire.size, targetAddr))
                                }
                            }
                        }
                    } catch (_: SocketTimeoutException) {
                        // poll stopFlag
                    } catch (_: Throwable) {
                        if (stopFlag.get()) break
                    }
                }
            }, "nv-enigma-local-$localWgPort").apply { isDaemon = true }

            val remoteThread = Thread({
                val buf = ByteArray(4096)
                val pkt = DatagramPacket(buf, buf.size)
                while (!stopFlag.get()) {
                    try {
                        pkt.length = buf.size
                        remoteSock.receive(pkt)
                        val n = pkt.length
                        if (n < WIRE_HEADER_LEN + 2 + TAG_LEN) continue

                        val (dk, pdk) = synchronized(keyLock) { curDataKey to prevDataKey }
                        var decoded: ByteArray? = null
                        if (dk != null) {
                            val opened = openDataPacket(kb, dk, buf, n)
                            if (opened != null && opened.sessionId == sessionId) {
                                decoded = opened.wgPkt
                            }
                        }
                        if (decoded == null && pdk != null) {
                            val opened = openDataPacket(kb, pdk, buf, n)
                            if (opened != null && opened.sessionId == sessionId) {
                                decoded = opened.wgPkt
                            }
                        }
                        if (decoded == null) {
                            val nowSecs = System.currentTimeMillis() / 1000L
                            val hs = openHandshake(kb, buf, n, nowSecs)
                            if (hs != null && hs.sessionId == sessionId && replayCache.checkAndInsert(hs.salt, nowSecs)) {
                                decoded = hs.wgPkt
                            }
                        }

                        if (decoded != null) {
                            val peer = lastLocalPeer.get()
                            if (peer != null) {
                                runCatching {
                                    localSock.send(DatagramPacket(decoded, decoded.size, peer))
                                }
                            }
                        }
                    } catch (_: SocketTimeoutException) {
                        // poll stopFlag
                    } catch (_: Throwable) {
                        if (stopFlag.get()) break
                    }
                }
            }, "nv-enigma-remote-$localWgPort").apply { isDaemon = true }

            holder = EnigmaClientTunnel(
                localWgPort = localWgPort,
                localSock = localSock,
                remoteSock = remoteSock,
                stopFlag = stopFlag,
                localThread = localThread,
                remoteThread = remoteThread,
            )

            logFn(
                String.format(
                    "[Enigma Android] Локальный роторный шлюз 127.0.0.1:%d -> %s:%d (session %08X, mimic=%s)",
                    localWgPort, resolvedIp.hostAddress, serverPort, sessionId,
                    if (mimicMode == MIMIC_AUTO) "AUTO" else mimicLabel(mimicMode)
                )
            )
            localThread.start()
            remoteThread.start()
            return holder
        }
    }
}

/**
 * Pure-Kotlin RFC 8439 ChaCha20-Poly1305 AEAD fallback for Android API 24-27 or JVMs without JCA ChaCha20-Poly1305.
 */
internal object PureChaCha20Poly1305 {
    private val SIGMA = intArrayOf(0x61707865, 0x3320646e, 0x79622d32, 0x6b206574)

    private fun rotl32(v: Int, n: Int): Int = (v shl n) or (v ushr (32 - n))

    private fun leToInt(b: ByteArray, off: Int): Int =
        (b[off].toInt() and 0xFF) or
            ((b[off + 1].toInt() and 0xFF) shl 8) or
            ((b[off + 2].toInt() and 0xFF) shl 16) or
            ((b[off + 3].toInt() and 0xFF) shl 24)

    private fun intToLe(v: Int, out: ByteArray, off: Int) {
        out[off] = (v and 0xFF).toByte()
        out[off + 1] = ((v ushr 8) and 0xFF).toByte()
        out[off + 2] = ((v ushr 16) and 0xFF).toByte()
        out[off + 3] = ((v ushr 24) and 0xFF).toByte()
    }

    private fun qr(s: IntArray, a: Int, b: Int, c: Int, d: Int) {
        s[a] += s[b]; s[d] = rotl32(s[d] xor s[a], 16)
        s[c] += s[d]; s[b] = rotl32(s[b] xor s[c], 12)
        s[a] += s[b]; s[d] = rotl32(s[d] xor s[a], 8)
        s[c] += s[d]; s[b] = rotl32(s[b] xor s[c], 7)
    }

    private fun chacha20Block(key: ByteArray, counter: Int, nonce: ByteArray): ByteArray {
        val init = IntArray(16)
        init[0] = SIGMA[0]; init[1] = SIGMA[1]; init[2] = SIGMA[2]; init[3] = SIGMA[3]
        for (i in 0 until 8) init[4 + i] = leToInt(key, i * 4)
        init[12] = counter
        init[13] = leToInt(nonce, 0)
        init[14] = leToInt(nonce, 4)
        init[15] = leToInt(nonce, 8)

        val x = init.copyOf()
        for (i in 0 until 10) {
            qr(x, 0, 4, 8, 12); qr(x, 1, 5, 9, 13); qr(x, 2, 6, 10, 14); qr(x, 3, 7, 11, 15)
            qr(x, 0, 5, 10, 15); qr(x, 1, 6, 11, 12); qr(x, 2, 7, 8, 13); qr(x, 3, 4, 9, 14)
        }
        val out = ByteArray(64)
        for (i in 0 until 16) intToLe(x[i] + init[i], out, i * 4)
        return out
    }

    private fun chacha20Xor(key: ByteArray, initialCounter: Int, nonce: ByteArray, input: ByteArray): ByteArray {
        val out = ByteArray(input.size)
        var counter = initialCounter
        var off = 0
        while (off < input.size) {
            val ks = chacha20Block(key, counter++, nonce)
            val take = minOf(64, input.size - off)
            for (i in 0 until take) {
                out[off + i] = (input[off + i].toInt() xor ks[i].toInt()).toByte()
            }
            off += take
        }
        return out
    }

    private fun poly1305Tag(otk: ByteArray, aad: ByteArray, ct: ByteArray): ByteArray {
        // Clamp r (16 bytes LE) and s (16 bytes LE) using 26-bit limbs (RFC 8439 / Donna)
        val r0 = (leToInt(otk, 0) and 0x03FFFFFF).toLong() and 0xFFFFFFFFL
        val r1 = ((leToInt(otk, 3) ushr 2) and 0x03FFFF03).toLong() and 0xFFFFFFFFL
        val r2 = ((leToInt(otk, 6) ushr 4) and 0x03FFC0FF).toLong() and 0xFFFFFFFFL
        val r3 = ((leToInt(otk, 9) ushr 6) and 0x03F03FFF).toLong() and 0xFFFFFFFFL
        val r4 = ((leToInt(otk, 12) ushr 8) and 0x000FFFFF).toLong() and 0xFFFFFFFFL

        val s1 = r1 * 5L; val s2 = r2 * 5L; val s3 = r3 * 5L; val s4 = r4 * 5L

        var h0 = 0L; var h1 = 0L; var h2 = 0L; var h3 = 0L; var h4 = 0L

        fun processBlock(block: ByteArray, len: Int) {
            val padded = ByteArray(17)
            System.arraycopy(block, 0, padded, 0, len)
            padded[len] = 1
            val t0 = leToInt(padded, 0).toLong() and 0xFFFFFFFFL
            val t1 = leToInt(padded, 4).toLong() and 0xFFFFFFFFL
            val t2 = leToInt(padded, 8).toLong() and 0xFFFFFFFFL
            val t3 = leToInt(padded, 12).toLong() and 0xFFFFFFFFL
            val hibit = (padded[16].toLong() and 0xFFL) shl 24

            h0 += t0 and 0x3FFFFFFL
            h1 += ((t0 ushr 26) or (t1 shl 6)) and 0x3FFFFFFL
            h2 += ((t1 ushr 20) or (t2 shl 12)) and 0x3FFFFFFL
            h3 += ((t2 ushr 14) or (t3 shl 18)) and 0x3FFFFFFL
            h4 += (t3 ushr 8) or hibit

            val d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1
            val d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2
            val d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3
            val d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4
            val d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0

            var c = d0 ushr 26; h0 = d0 and 0x3FFFFFFL
            val b1 = d1 + c; c = b1 ushr 26; h1 = b1 and 0x3FFFFFFL
            val b2 = d2 + c; c = b2 ushr 26; h2 = b2 and 0x3FFFFFFL
            val b3 = d3 + c; c = b3 ushr 26; h3 = b3 and 0x3FFFFFFL
            val b4 = d4 + c; c = b4 ushr 26; h4 = b4 and 0x3FFFFFFL
            h0 += c * 5L; c = h0 ushr 26; h0 = h0 and 0x3FFFFFFL
            h1 += c
        }

        val aadPad = (16 - (aad.size % 16)) % 16
        val ctPad = (16 - (ct.size % 16)) % 16
        val macInput = ByteArray(aad.size + aadPad + ct.size + ctPad + 16)
        var pos = 0
        System.arraycopy(aad, 0, macInput, pos, aad.size); pos += aad.size + aadPad
        System.arraycopy(ct, 0, macInput, pos, ct.size); pos += ct.size + ctPad
        ByteBuffer.wrap(macInput, pos, 16).order(ByteOrder.LITTLE_ENDIAN)
            .putLong(aad.size.toLong())
            .putLong(ct.size.toLong())

        var off = 0
        while (off < macInput.size) {
            val take = minOf(16, macInput.size - off)
            processBlock(macInput.copyOfRange(off, off + take), take)
            off += take
        }

        var c = h1 ushr 26; h1 = h1 and 0x3FFFFFFL
        h2 += c; c = h2 ushr 26; h2 = h2 and 0x3FFFFFFL
        h3 += c; c = h3 ushr 26; h3 = h3 and 0x3FFFFFFL
        h4 += c; c = h4 ushr 26; h4 = h4 and 0x3FFFFFFL
        h0 += c * 5L; c = h0 ushr 26; h0 = h0 and 0x3FFFFFFL
        h1 += c

        var g0 = h0 + 5L; c = g0 ushr 26; g0 = g0 and 0x3FFFFFFL
        var g1 = h1 + c; c = g1 ushr 26; g1 = g1 and 0x3FFFFFFL
        var g2 = h2 + c; c = g2 ushr 26; g2 = g2 and 0x3FFFFFFL
        var g3 = h3 + c; c = g3 ushr 26; g3 = g3 and 0x3FFFFFFL
        var g4 = h4 + c - (1L shl 26)

        val mask = (g4 ushr 63) - 1L
        g0 = g0 and mask; g1 = g1 and mask; g2 = g2 and mask; g3 = g3 and mask; g4 = g4 and mask
        val invMask = mask.inv()
        h0 = (h0 and invMask) or g0
        h1 = (h1 and invMask) or g1
        h2 = (h2 and invMask) or g2
        h3 = (h3 and invMask) or g3
        h4 = (h4 and invMask) or g4

        var f0 = ((h0 or (h1 shl 26)) and 0xFFFFFFFFL) + (leToInt(otk, 16).toLong() and 0xFFFFFFFFL)
        var f1 = (((h1 ushr 6) or (h2 shl 20)) and 0xFFFFFFFFL) + (leToInt(otk, 20).toLong() and 0xFFFFFFFFL) + (f0 ushr 32)
        var f2 = (((h2 ushr 12) or (h3 shl 14)) and 0xFFFFFFFFL) + (leToInt(otk, 24).toLong() and 0xFFFFFFFFL) + (f1 ushr 32)
        var f3 = (((h3 ushr 18) or (h4 shl 8)) and 0xFFFFFFFFL) + (leToInt(otk, 28).toLong() and 0xFFFFFFFFL) + (f2 ushr 32)

        val tag = ByteArray(16)
        intToLe(f0.toInt(), tag, 0)
        intToLe(f1.toInt(), tag, 4)
        intToLe(f2.toInt(), tag, 8)
        intToLe(f3.toInt(), tag, 12)
        return tag
    }

    fun seal(key: ByteArray, nonce: ByteArray, aad: ByteArray, plain: ByteArray): ByteArray {
        val otk = chacha20Block(key, 0, nonce)
        val ct = chacha20Xor(key, 1, nonce, plain)
        val tag = poly1305Tag(otk, aad, ct)
        val out = ByteArray(ct.size + 16)
        System.arraycopy(ct, 0, out, 0, ct.size)
        System.arraycopy(tag, 0, out, ct.size, 16)
        return out
    }

    fun open(key: ByteArray, nonce: ByteArray, aad: ByteArray, cipherWithTag: ByteArray): ByteArray? {
        if (cipherWithTag.size < 16) return null
        val ctLen = cipherWithTag.size - 16
        val ct = cipherWithTag.copyOfRange(0, ctLen)
        val givenTag = cipherWithTag.copyOfRange(ctLen, cipherWithTag.size)
        val otk = chacha20Block(key, 0, nonce)
        val expectedTag = poly1305Tag(otk, aad, ct)
        var diff = 0
        for (i in 0 until 16) {
            diff = diff or (givenTag[i].toInt() xor expectedTag[i].toInt())
        }
        if (diff != 0) return null
        return chacha20Xor(key, 1, nonce, ct)
    }
}
