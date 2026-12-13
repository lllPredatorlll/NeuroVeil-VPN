package com.neuroveil.vpn2

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.MessageDigest

class EnigmaClientTunnelTest {

    private fun sha256Hex(bytes: ByteArray): String {
        val d = MessageDigest.getInstance("SHA-256").digest(bytes)
        return d.joinToString("") { "%02x".format(it) }
    }

    private fun toHex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(it) }

    @Test
    fun matchesRustEnigmaWireVectorsByteForByte() {
        val raw = ByteArray(EnigmaClientTunnel.KEYBOOK_LEN)
        val magic = "NVENIGMA_KEY_V1\u0000".toByteArray(Charsets.US_ASCII)
        System.arraycopy(magic, 0, raw, 0, 16)
        for (i in 16 until EnigmaClientTunnel.KEYBOOK_LEN) {
            raw[i] = ((i * 31 + 17) and 0xFF).toByte()
        }
        val kb = EnigmaClientTunnel.Companion.Keybook(raw)

        val wgInit = ByteArray(148)
        wgInit[0] = 1
        for (i in 4 until 148) {
            wgInit[i] = ((i * 13 + 7) and 0xFF).toByte()
        }
        val wgData = ByteArray(96)
        wgData[0] = 4
        for (i in 4 until 96) {
            wgData[i] = ((i * 19 + 3) and 0xFF).toByte()
        }

        val sid = 0xCAFEBABE.toInt()
        val rand8 = byteArrayOf(
            0xA1.toByte(), 0xB2.toByte(), 0xC3.toByte(), 0xD4.toByte(),
            0xE5.toByte(), 0xF6.toByte(), 0x07, 0x18
        )
        val now = 1795600020L

        val sealedHs = EnigmaClientTunnel.sealHandshakeWithSalt(
            kb, wgInit, sid, rand8, now, EnigmaClientTunnel.MIMIC_AUTO
        )
        assertEquals(333, sealedHs.wire.size)
        assertEquals(114, sealedHs.meta.r1)
        assertEquals(66, sealedHs.meta.r2)
        assertEquals(27, sealedHs.meta.r3)
        assertEquals(1, sealedHs.meta.mimicMode)
        assertTrue(sealedHs.meta.swapped)
        assertEquals(
            "5f45aa0cebb6396501c583a7bd96dd4a8e6e90e0137dabed5c2748282028ee10",
            toHex(sealedHs.dataKey)
        )
        assertEquals(
            "dcc72e747b84dd9c356d8a93541c064dac93eb66e7387856606817407aa26e0b",
            sha256Hex(sealedHs.wire)
        )

        val openedHs = EnigmaClientTunnel.openHandshake(kb, sealedHs.wire, sealedHs.wire.size, now)
        assertNotNull(openedHs)
        assertArrayEquals(wgInit, openedHs!!.wgPkt)
        assertEquals(sid, openedHs.sessionId)
        assertArrayEquals(sealedHs.dataKey, openedHs.dataKey)

        val dtWire = EnigmaClientTunnel.sealDataPacket(
            kb, sealedHs.dataKey, sid, 4242L, wgData, wgData.size, EnigmaClientTunnel.MIMIC_AUTO
        )
        assertNotNull(dtWire)
        assertEquals(211, dtWire!!.size)
        assertEquals(
            "b4766c1a9beae45b44bb0d8988392a8d2f5f63492b43c7932b7258fe4d3389ee",
            sha256Hex(dtWire)
        )

        val openedDt = EnigmaClientTunnel.openDataPacket(kb, sealedHs.dataKey, dtWire, dtWire.size)
        assertNotNull(openedDt)
        assertArrayEquals(wgData, openedDt!!.wgPkt)
        assertEquals(sid, openedDt.sessionId)
        assertEquals(4242L, openedDt.seq)

        // Decoy must fail both handshake and data authentication
        val decoy = EnigmaClientTunnel.buildDecoyPacket(kb, ByteArray(16) { 77 }, EnigmaClientTunnel.MIMIC_AUTO)
        assertNull(EnigmaClientTunnel.openHandshake(kb, decoy, decoy.size, now))
        assertNull(EnigmaClientTunnel.openDataPacket(kb, sealedHs.dataKey, decoy, decoy.size))

        // Verify PureChaCha20Poly1305 fallback matches JCA ChaCha20-Poly1305 byte-for-byte
        val testKey = ByteArray(32) { (it * 7 + 1).toByte() }
        val testNonce = ByteArray(12) { (it * 11 + 3).toByte() }
        val testAad = ByteArray(24) { (it * 5 + 9).toByte() }
        val testPlain = ByteArray(173) { (it * 13 + 2).toByte() }
        val jcaCt = EnigmaClientTunnel.aeadSeal(testKey, testNonce, testAad, testPlain)
        val pureCt = PureChaCha20Poly1305.seal(testKey, testNonce, testAad, testPlain)
        assertArrayEquals(jcaCt, pureCt)
        val pureDec = PureChaCha20Poly1305.open(testKey, testNonce, testAad, pureCt)
        assertNotNull(pureDec)
        assertArrayEquals(testPlain, pureDec)
    }
}
