/*
 * NeuroVeil Enigma v2 "Hydra" — Micro-Flow HTTPS/TLS 1.3 Anti-DPI Server Daemon
 * Defeats 16KB TCP cutoff DPI & active probing via short-lived TLS 1.3 HTTP/1.1 micro-flows.
 * Supports Dual-Stack IPv4 + IPv6, TLS 1.3 session resumption, coalesced WireGuard batching,
 * and realistic nginx/HTML decoy fallback on invalid/probing requests.
 *
 * Build on Linux VPS:
 *   gcc -O3 -std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -o /usr/local/bin/neuroveil-hydra-srv \
 *       /usr/local/src/neuroveil-hydra-srv.c -lssl -lcrypto -lpthread
 *
 * Usage:
 *   neuroveil-hydra-srv <listen_port> <wg_upstream_port> <keybook.nvkey> <cert.pem> <key.pem>
 */

#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <ctype.h>
#include <time.h>
#include <errno.h>

#ifndef HYDRA_SELF_TEST
#include <unistd.h>
#include <fcntl.h>
#include <signal.h>
#include <pthread.h>
#include <arpa/inet.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sys/socket.h>
#include <sys/epoll.h>
#include <sys/time.h>
#include <openssl/ssl.h>
#include <openssl/err.h>
#endif

#define ENIGMA_KEYBOOK_LEN   16384
#define ENIGMA_MASTER_OFF    16
#define ENIGMA_HINT_OFF      48
#define ENIGMA_ROTORS_OFF    80
#define ENIGMA_CORPUS_OFF    8272
#define ENIGMA_CORPUS_LEN    8112
#define HYDRA_TIME_SLOT      30
#define HYDRA_TAG_LEN        16
#define MAX_WG_PKT           2048
#define MAX_HTTP_HDR         8192
#define MAX_HTTP_BODY        65536
#define MAX_SESSIONS         128
#define RX_QUEUE_CAP         512
#define SESSION_IDLE_SECS    180
#define MAX_ACTIVE_CONNS     256

static inline uint32_t load32_le(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}
static inline void store32_le(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xff);
    p[1] = (uint8_t)((v >> 8) & 0xff);
    p[2] = (uint8_t)((v >> 16) & 0xff);
    p[3] = (uint8_t)((v >> 24) & 0xff);
}
static inline void store64_le(uint8_t *p, uint64_t v) {
    for (int i = 0; i < 8; i++) p[i] = (uint8_t)((v >> (8 * i)) & 0xff);
}
static inline uint32_t load32_be(const uint8_t *p) {
    return ((uint32_t)p[0] << 24) | ((uint32_t)p[1] << 16) | ((uint32_t)p[2] << 8) | (uint32_t)p[3];
}
static inline void store32_be(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)((v >> 24) & 0xff);
    p[1] = (uint8_t)((v >> 16) & 0xff);
    p[2] = (uint8_t)((v >> 8) & 0xff);
    p[3] = (uint8_t)(v & 0xff);
}
static inline uint16_t load16_be(const uint8_t *p) {
    return (uint16_t)(((uint16_t)p[0] << 8) | (uint16_t)p[1]);
}
static inline void store16_be(uint8_t *p, uint16_t v) {
    p[0] = (uint8_t)((v >> 8) & 0xff);
    p[1] = (uint8_t)(v & 0xff);
}
static inline uint64_t load64_be(const uint8_t *p) {
    uint64_t v = 0;
    for (int i = 0; i < 8; i++) v = (v << 8) | (uint64_t)p[i];
    return v;
}
static inline void store64_be(uint8_t *p, uint64_t v) {
    for (int i = 0; i < 8; i++) p[7 - i] = (uint8_t)((v >> (8 * i)) & 0xff);
}
static inline uint32_t rotl32(uint32_t x, int n) {
    return (x << n) | (x >> (32 - n));
}
static inline uint32_t rotr32(uint32_t x, int n) {
    return (x >> n) | (x << (32 - n));
}

/* ==================== SHA-256 & HMAC-SHA256 ==================== */
typedef struct {
    uint32_t state[8];
    uint64_t bitlen;
    uint8_t data[64];
    size_t datalen;
} sha256_ctx;

static const uint32_t K256[64] = {
    0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
    0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
    0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
    0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
    0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
    0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
    0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
    0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2
};

static void sha256_transform(sha256_ctx *ctx, const uint8_t data[64]) {
    uint32_t m[64], a, b, c, d, e, f, g, h;
    for (int i = 0; i < 16; i++) m[i] = load32_be(data + i * 4);
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = rotr32(m[i - 15], 7) ^ rotr32(m[i - 15], 18) ^ (m[i - 15] >> 3);
        uint32_t s1 = rotr32(m[i - 2], 17) ^ rotr32(m[i - 2], 19) ^ (m[i - 2] >> 10);
        m[i] = m[i - 16] + s0 + m[i - 7] + s1;
    }
    a = ctx->state[0]; b = ctx->state[1]; c = ctx->state[2]; d = ctx->state[3];
    e = ctx->state[4]; f = ctx->state[5]; g = ctx->state[6]; h = ctx->state[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = rotr32(e, 6) ^ rotr32(e, 11) ^ rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + K256[i] + m[i];
        uint32_t S0 = rotr32(a, 2) ^ rotr32(a, 13) ^ rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    ctx->state[0] += a; ctx->state[1] += b; ctx->state[2] += c; ctx->state[3] += d;
    ctx->state[4] += e; ctx->state[5] += f; ctx->state[6] += g; ctx->state[7] += h;
}

static void sha256_init(sha256_ctx *ctx) {
    ctx->datalen = 0;
    ctx->bitlen = 0;
    ctx->state[0] = 0x6a09e667; ctx->state[1] = 0xbb67ae85;
    ctx->state[2] = 0x3c6ef372; ctx->state[3] = 0xa54ff53a;
    ctx->state[4] = 0x510e527f; ctx->state[5] = 0x9b05688c;
    ctx->state[6] = 0x1f83d9ab; ctx->state[7] = 0x5be0cd19;
}

static void sha256_update(sha256_ctx *ctx, const uint8_t *data, size_t len) {
    for (size_t i = 0; i < len; i++) {
        ctx->data[ctx->datalen++] = data[i];
        if (ctx->datalen == 64) {
            sha256_transform(ctx, ctx->data);
            ctx->bitlen += 512;
            ctx->datalen = 0;
        }
    }
}

static void sha256_final(sha256_ctx *ctx, uint8_t hash[32]) {
    size_t i = ctx->datalen;
    if (ctx->datalen < 56) {
        ctx->data[i++] = 0x80;
        while (i < 56) ctx->data[i++] = 0x00;
    } else {
        ctx->data[i++] = 0x80;
        while (i < 64) ctx->data[i++] = 0x00;
        sha256_transform(ctx, ctx->data);
        memset(ctx->data, 0, 56);
    }
    ctx->bitlen += ctx->datalen * 8;
    store64_be(ctx->data + 56, ctx->bitlen);
    sha256_transform(ctx, ctx->data);
    for (int j = 0; j < 8; j++) store32_be(hash + j * 4, ctx->state[j]);
}

static void sha256_once(const uint8_t *data, size_t len, uint8_t out[32]) {
    sha256_ctx ctx;
    sha256_init(&ctx);
    sha256_update(&ctx, data, len);
    sha256_final(&ctx, out);
}

static void hmac_sha256(const uint8_t *key, size_t key_len,
                        const uint8_t *msg, size_t msg_len,
                        uint8_t out[32]) {
    uint8_t k_pad[64], ipad[64], opad[64], inner_hash[32];
    sha256_ctx ctx;
    memset(k_pad, 0, sizeof(k_pad));
    if (key_len > 64) sha256_once(key, key_len, k_pad);
    else memcpy(k_pad, key, key_len);
    for (int i = 0; i < 64; i++) {
        ipad[i] = k_pad[i] ^ 0x36;
        opad[i] = k_pad[i] ^ 0x5c;
    }
    sha256_init(&ctx);
    sha256_update(&ctx, ipad, 64);
    sha256_update(&ctx, msg, msg_len);
    sha256_final(&ctx, inner_hash);
    sha256_init(&ctx);
    sha256_update(&ctx, opad, 64);
    sha256_update(&ctx, inner_hash, 32);
    sha256_final(&ctx, out);
}

/* ==================== RFC 8439 ChaCha20 + Poly1305 ==================== */
#define QR(a, b, c, d) do { \
    a += b; d ^= a; d = rotl32(d, 16); \
    c += d; b ^= c; b = rotl32(b, 12); \
    a += b; d ^= a; d = rotl32(d, 8);  \
    c += d; b ^= c; b = rotl32(b, 7);  \
} while (0)

static void chacha20_block(const uint8_t key[32], uint32_t counter, const uint8_t nonce[12], uint8_t out[64]) {
    uint32_t s[16], x[16];
    s[0] = 0x61707865; s[1] = 0x3320646e; s[2] = 0x79622d32; s[3] = 0x6b206574;
    for (int i = 0; i < 8; i++) s[4 + i] = load32_le(key + i * 4);
    s[12] = counter;
    s[13] = load32_le(nonce);
    s[14] = load32_le(nonce + 4);
    s[15] = load32_le(nonce + 8);
    memcpy(x, s, sizeof(x));
    for (int i = 0; i < 10; i++) {
        QR(x[0], x[4], x[8],  x[12]);
        QR(x[1], x[5], x[9],  x[13]);
        QR(x[2], x[6], x[10], x[14]);
        QR(x[3], x[7], x[11], x[15]);
        QR(x[0], x[5], x[10], x[15]);
        QR(x[1], x[6], x[11], x[12]);
        QR(x[2], x[7], x[8],  x[13]);
        QR(x[3], x[4], x[9],  x[14]);
    }
    for (int i = 0; i < 16; i++) store32_le(out + i * 4, x[i] + s[i]);
}

static void chacha20_xor(const uint8_t key[32], uint32_t counter, const uint8_t nonce[12],
                         const uint8_t *in, uint8_t *out, size_t len) {
    uint8_t blk[64];
    size_t off = 0;
    while (off < len) {
        chacha20_block(key, counter++, nonce, blk);
        size_t take = len - off;
        if (take > 64) take = 64;
        for (size_t i = 0; i < take; i++) out[off + i] = in[off + i] ^ blk[i];
        off += take;
    }
}

typedef struct {
    uint32_t r[5], h[5], pad[4];
    uint8_t buf[16];
    size_t leftover;
} poly1305_ctx;

static void poly1305_init(poly1305_ctx *st, const uint8_t key[32]) {
    st->r[0] = (load32_le(key +  0)     ) & 0x3ffffff;
    st->r[1] = (load32_le(key +  3) >> 2) & 0x3ffff03;
    st->r[2] = (load32_le(key +  6) >> 4) & 0x3ffc0ff;
    st->r[3] = (load32_le(key +  9) >> 6) & 0x3f03fff;
    st->r[4] = (load32_le(key + 12) >> 8) & 0x00fffff;
    st->h[0] = st->h[1] = st->h[2] = st->h[3] = st->h[4] = 0;
    st->pad[0] = load32_le(key + 16);
    st->pad[1] = load32_le(key + 20);
    st->pad[2] = load32_le(key + 24);
    st->pad[3] = load32_le(key + 28);
    st->leftover = 0;
}

static void poly1305_blocks(poly1305_ctx *st, const uint8_t *m, size_t bytes, int is_final) {
    const uint32_t hibit = is_final ? 0 : (1U << 24);
    uint32_t r0 = st->r[0], r1 = st->r[1], r2 = st->r[2], r3 = st->r[3], r4 = st->r[4];
    uint32_t s1 = r1 * 5, s2 = r2 * 5, s3 = r3 * 5, s4 = r4 * 5;
    uint32_t h0 = st->h[0], h1 = st->h[1], h2 = st->h[2], h3 = st->h[3], h4 = st->h[4];
    while (bytes >= 16) {
        h0 += (load32_le(m +  0)     ) & 0x3ffffff;
        h1 += (load32_le(m +  3) >> 2) & 0x3ffffff;
        h2 += (load32_le(m +  6) >> 4) & 0x3ffffff;
        h3 += (load32_le(m +  9) >> 6) & 0x3ffffff;
        h4 += (load32_le(m + 12) >> 8) | hibit;

        uint64_t d0 = (uint64_t)h0*r0 + (uint64_t)h1*s4 + (uint64_t)h2*s3 + (uint64_t)h3*s2 + (uint64_t)h4*s1;
        uint64_t d1 = (uint64_t)h0*r1 + (uint64_t)h1*r0 + (uint64_t)h2*s4 + (uint64_t)h3*s3 + (uint64_t)h4*s2;
        uint64_t d2 = (uint64_t)h0*r2 + (uint64_t)h1*r1 + (uint64_t)h2*r0 + (uint64_t)h3*s4 + (uint64_t)h4*s3;
        uint64_t d3 = (uint64_t)h0*r3 + (uint64_t)h1*r2 + (uint64_t)h2*r1 + (uint64_t)h3*r0 + (uint64_t)h4*s4;
        uint64_t d4 = (uint64_t)h0*r4 + (uint64_t)h1*r3 + (uint64_t)h2*r2 + (uint64_t)h3*r1 + (uint64_t)h4*r0;

        uint32_t c = (uint32_t)(d0 >> 26); h0 = (uint32_t)d0 & 0x3ffffff;
        d1 += c; c = (uint32_t)(d1 >> 26); h1 = (uint32_t)d1 & 0x3ffffff;
        d2 += c; c = (uint32_t)(d2 >> 26); h2 = (uint32_t)d2 & 0x3ffffff;
        d3 += c; c = (uint32_t)(d3 >> 26); h3 = (uint32_t)d3 & 0x3ffffff;
        d4 += c; c = (uint32_t)(d4 >> 26); h4 = (uint32_t)d4 & 0x3ffffff;
        h0 += c * 5; c = h0 >> 26; h0 &= 0x3ffffff;
        h1 += c;
        m += 16; bytes -= 16;
    }
    st->h[0] = h0; st->h[1] = h1; st->h[2] = h2; st->h[3] = h3; st->h[4] = h4;
}

static void poly1305_update(poly1305_ctx *st, const uint8_t *m, size_t bytes) {
    if (st->leftover) {
        size_t want = 16 - st->leftover;
        if (want > bytes) want = bytes;
        memcpy(st->buf + st->leftover, m, want);
        bytes -= want; m += want; st->leftover += want;
        if (st->leftover < 16) return;
        poly1305_blocks(st, st->buf, 16, 0);
        st->leftover = 0;
    }
    if (bytes >= 16) {
        size_t want = bytes & ~((size_t)15);
        poly1305_blocks(st, m, want, 0);
        m += want; bytes -= want;
    }
    if (bytes) {
        memcpy(st->buf, m, bytes);
        st->leftover = bytes;
    }
}

static void poly1305_finish(poly1305_ctx *st, uint8_t mac[16]) {
    if (st->leftover) {
        st->buf[st->leftover++] = 1;
        while (st->leftover < 16) st->buf[st->leftover++] = 0;
        poly1305_blocks(st, st->buf, 16, 1);
    }
    uint32_t h0 = st->h[0], h1 = st->h[1], h2 = st->h[2], h3 = st->h[3], h4 = st->h[4];
    uint32_t c = h1 >> 26; h1 &= 0x3ffffff;
    h2 += c; c = h2 >> 26; h2 &= 0x3ffffff;
    h3 += c; c = h3 >> 26; h3 &= 0x3ffffff;
    h4 += c; c = h4 >> 26; h4 &= 0x3ffffff;
    h0 += c * 5; c = h0 >> 26; h0 &= 0x3ffffff;
    h1 += c;

    uint32_t g0 = h0 + 5; c = g0 >> 26; g0 &= 0x3ffffff;
    uint32_t g1 = h1 + c; c = g1 >> 26; g1 &= 0x3ffffff;
    uint32_t g2 = h2 + c; c = g2 >> 26; g2 &= 0x3ffffff;
    uint32_t g3 = h3 + c; c = g3 >> 26; g3 &= 0x3ffffff;
    uint32_t g4 = h4 + c - (1U << 26);

    uint32_t mask = (g4 >> 31) - 1;
    g0 &= mask; g1 &= mask; g2 &= mask; g3 &= mask; g4 &= mask;
    mask = ~mask;
    h0 = (h0 & mask) | g0; h1 = (h1 & mask) | g1; h2 = (h2 & mask) | g2;
    h3 = (h3 & mask) | g3; h4 = (h4 & mask) | g4;

    h0 = (h0      ) | (h1 << 26);
    h1 = (h1 >>  6) | (h2 << 20);
    h2 = (h2 >> 12) | (h3 << 14);
    h3 = (h3 >> 18) | (h4 <<  8);

    uint64_t f = (uint64_t)h0 + st->pad[0]; h0 = (uint32_t)f;
    f = (uint64_t)h1 + st->pad[1] + (f >> 32); h1 = (uint32_t)f;
    f = (uint64_t)h2 + st->pad[2] + (f >> 32); h2 = (uint32_t)f;
    f = (uint64_t)h3 + st->pad[3] + (f >> 32); h3 = (uint32_t)f;

    store32_le(mac +  0, h0);
    store32_le(mac +  4, h1);
    store32_le(mac +  8, h2);
    store32_le(mac + 12, h3);
}

static void poly1305_aead_tag(const uint8_t key[32], const uint8_t nonce[12],
                              const uint8_t *aad, size_t aad_len,
                              const uint8_t *ct, size_t ct_len,
                              uint8_t tag[16]) {
    uint8_t otk[64];
    chacha20_block(key, 0, nonce, otk);
    poly1305_ctx st;
    poly1305_init(&st, otk);
    static const uint8_t zeros[16] = {0};
    if (aad_len) {
        poly1305_update(&st, aad, aad_len);
        if (aad_len & 15) poly1305_update(&st, zeros, 16 - (aad_len & 15));
    }
    if (ct_len) {
        poly1305_update(&st, ct, ct_len);
        if (ct_len & 15) poly1305_update(&st, zeros, 16 - (ct_len & 15));
    }
    uint8_t lens[16];
    store64_le(lens, (uint64_t)aad_len);
    store64_le(lens + 8, (uint64_t)ct_len);
    poly1305_update(&st, lens, 16);
    poly1305_finish(&st, tag);
}

static int ct_memcmp(const uint8_t *a, const uint8_t *b, size_t n) {
    volatile uint8_t diff = 0;
    for (size_t i = 0; i < n; i++) diff |= (uint8_t)(a[i] ^ b[i]);
    return (int)diff;
}

static void aead_encrypt(const uint8_t key[32], const uint8_t nonce[12],
                         const uint8_t *aad, size_t aad_len,
                         const uint8_t *pt, size_t pt_len,
                         uint8_t *ct_out) {
    if (pt_len) chacha20_xor(key, 1, nonce, pt, ct_out, pt_len);
    poly1305_aead_tag(key, nonce, aad, aad_len, ct_out, pt_len, ct_out + pt_len);
}

static int aead_decrypt(const uint8_t key[32], const uint8_t nonce[12],
                        const uint8_t *aad, size_t aad_len,
                        const uint8_t *ct_and_tag, size_t total_len,
                        uint8_t *pt_out) {
    if (total_len < HYDRA_TAG_LEN) return -1;
    size_t ct_len = total_len - HYDRA_TAG_LEN;
    uint8_t expected[16];
    poly1305_aead_tag(key, nonce, aad, aad_len, ct_and_tag, ct_len, expected);
    if (ct_memcmp(expected, ct_and_tag + ct_len, 16) != 0) return -1;
    if (ct_len) chacha20_xor(key, 1, nonce, ct_and_tag, pt_out, ct_len);
    return (int)ct_len;
}

/* ==================== Hydra v2 Keybook & Auth ==================== */
static uint8_t g_keybook[ENIGMA_KEYBOOK_LEN];

static inline const uint8_t *kb_master(void) { return g_keybook + ENIGMA_MASTER_OFF; }
static inline const uint8_t *kb_hint(void)   { return g_keybook + ENIGMA_HINT_OFF; }
static inline const uint8_t *kb_rotor(uint8_t idx) { return g_keybook + ENIGMA_ROTORS_OFF + ((size_t)idx * 32); }

static void kb_copy_corpus(size_t offset, uint8_t *dst, size_t len) {
    if (!len) return;
    const uint8_t *corpus = g_keybook + ENIGMA_CORPUS_OFF;
    size_t idx = offset % ENIGMA_CORPUS_LEN;
    for (size_t i = 0; i < len; i++) {
        dst[i] = corpus[idx++];
        if (idx >= ENIGMA_CORPUS_LEN) idx = 0;
    }
}

static int hex_nibble(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static int parse_hex_bytes(const char *hex, uint8_t *out, size_t out_len) {
    for (size_t i = 0; i < out_len; i++) {
        int hi = hex_nibble(hex[i * 2]);
        int lo = hex_nibble(hex[i * 2 + 1]);
        if (hi < 0 || lo < 0) return -1;
        out[i] = (uint8_t)((hi << 4) | lo);
    }
    return 0;
}

/*
 * Verify 32-byte token: [session_id(8) || req_nonce(8) || auth_tag(16)]
 * auth_tag = HMAC-SHA256(hint_key, "HYDRA_V2_AUTH" || slot_be8 || session_id(8) || req_nonce(8))[0..16]
 */
static int hydra_verify_token(const uint8_t token[32], uint64_t now_secs,
                              uint64_t *out_sid, uint64_t *out_slot) {
    uint64_t cur_slot = now_secs / HYDRA_TIME_SLOT;
    static const int64_t offsets[9] = { 0, -1, 1, -2, 2, -3, 3, -4, 4 };
    uint8_t msg[13 + 8 + 8 + 8];
    memcpy(msg, "HYDRA_V2_AUTH", 13);
    memcpy(msg + 21, token, 16); /* session_id(8) || req_nonce(8) */

    for (int i = 0; i < 9; i++) {
        int64_t cand = (int64_t)cur_slot + offsets[i];
        if (cand < 0) continue;
        uint64_t slot = (uint64_t)cand;
        store64_be(msg + 13, slot);
        uint8_t mac[32];
        hmac_sha256(kb_hint(), 32, msg, sizeof(msg), mac);
        if (ct_memcmp(mac, token + 16, 16) == 0) {
            *out_sid = load64_be(token);
            *out_slot = slot;
            return 0;
        }
    }
    return -1;
}

static void hydra_derive_keys(uint64_t slot, const uint8_t sid_and_nonce[16],
                              uint8_t c2s_key[32], uint8_t s2c_key[32],
                              uint8_t c2s_nonce[12], uint8_t s2c_nonce[12]) {
    uint8_t rot_msg[12 + 8 + 16];
    memcpy(rot_msg, "HYDRA_V2_ROT", 12);
    store64_be(rot_msg + 12, slot);
    memcpy(rot_msg + 20, sid_and_nonce, 16);
    uint8_t rot_hash[32];
    hmac_sha256(kb_master(), 32, rot_msg, sizeof(rot_msg), rot_hash);
    uint8_t r1 = rot_hash[0], r2 = rot_hash[1], r3 = rot_hash[2];

    uint8_t kmsg[12 + 32 + 32 + 32 + 8];
    memcpy(kmsg + 12, kb_rotor(r1), 32);
    memcpy(kmsg + 44, kb_rotor(r2), 32);
    memcpy(kmsg + 76, kb_rotor(r3), 32);
    memcpy(kmsg + 108, sid_and_nonce + 8, 8); /* req_nonce */

    memcpy(kmsg, "HYDRA_V2_C2S", 12);
    hmac_sha256(kb_master(), 32, kmsg, sizeof(kmsg), c2s_key);

    memcpy(kmsg, "HYDRA_V2_S2C", 12);
    hmac_sha256(kb_master(), 32, kmsg, sizeof(kmsg), s2c_key);

    c2s_nonce[0] = 0x43; c2s_nonce[1] = 0x32; c2s_nonce[2] = 0x53; c2s_nonce[3] = 0x02;
    memcpy(c2s_nonce + 4, sid_and_nonce + 8, 8);

    s2c_nonce[0] = 0x53; s2c_nonce[1] = 0x32; s2c_nonce[2] = 0x43; s2c_nonce[3] = 0x02;
    memcpy(s2c_nonce + 4, sid_and_nonce + 8, 8);
}

#ifndef HYDRA_SELF_TEST

/* ==================== Session & WireGuard RX Queue ==================== */
typedef struct {
    uint16_t len;
    uint8_t data[MAX_WG_PKT];
} wg_pkt_slot_t;

typedef struct {
    int in_use;
    int refcount;
    uint64_t session_id;
    int wg_fd;
    time_t last_seen;

    pthread_mutex_t q_lock;
    pthread_cond_t q_cond;
    wg_pkt_slot_t rx_q[RX_QUEUE_CAP];
    size_t q_head;
    size_t q_tail;
    size_t q_count;
} hydra_session_t;

/* Thread-safe replay protection table for (matched_slot, req_nonce[8]) */
#define HYDRA_REPLAY_CAP 16384
typedef struct {
    uint64_t slot;
    uint8_t nonce[8];
    uint8_t used;
} hydra_replay_entry_t;

static hydra_replay_entry_t g_replay_table[HYDRA_REPLAY_CAP];
static pthread_mutex_t g_replay_lock = PTHREAD_MUTEX_INITIALIZER;

static int hydra_replay_check_and_insert(uint64_t slot, const uint8_t req_nonce[8], uint64_t now_secs) {
    uint64_t cur_slot = now_secs / HYDRA_TIME_SLOT;
    uint64_t min_valid = (cur_slot > 5) ? (cur_slot - 5) : 0;

    uint64_t h = slot * 11400714819323198485ULL;
    for (int i = 0; i < 8; i++) {
        h ^= ((uint64_t)req_nonce[i] << ((i & 7) * 8));
        h *= 1099511628211ULL;
    }
    size_t start = (size_t)(h & (HYDRA_REPLAY_CAP - 1));

    pthread_mutex_lock(&g_replay_lock);
    size_t free_idx = (size_t)-1;
    for (size_t probe = 0; probe < 64; probe++) {
        size_t idx = (start + probe) & (HYDRA_REPLAY_CAP - 1);
        hydra_replay_entry_t *e = &g_replay_table[idx];
        if (e->used && e->slot < min_valid) {
            e->used = 0;
        }
        if (e->used) {
            if (e->slot == slot && memcmp(e->nonce, req_nonce, 8) == 0) {
                pthread_mutex_unlock(&g_replay_lock);
                return -1; /* Replay detected */
            }
        } else if (free_idx == (size_t)-1) {
            free_idx = idx;
        }
    }
    if (free_idx == (size_t)-1) {
        /* Evict primary slot on heavy load rather than allowing replay */
        free_idx = start;
    }
    g_replay_table[free_idx].slot = slot;
    memcpy(g_replay_table[free_idx].nonce, req_nonce, 8);
    g_replay_table[free_idx].used = 1;
    pthread_mutex_unlock(&g_replay_lock);
    return 0;
}

static uint64_t mono_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000L);
}

static hydra_session_t g_sessions[MAX_SESSIONS];
static pthread_mutex_t g_sessions_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_wg_epoll_fd = -1;
static uint16_t g_wg_port = 51820;
static SSL_CTX *g_ssl_ctx = NULL;
static volatile sig_atomic_t g_running = 1;
static pthread_mutex_t g_conn_cnt_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_active_conns = 0;

static void handle_sig(int s) { (void)s; g_running = 0; }

static int set_nonblocking(int fd) {
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags < 0) return -1;
    return fcntl(fd, F_SETFL, flags | O_NONBLOCK);
}

static int create_wg_socket(void) {
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    if (fd < 0) return -1;
    int sz = 2 * 1024 * 1024;
    setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &sz, sizeof(sz));
    setsockopt(fd, SOL_SOCKET, SO_SNDBUF, &sz, sizeof(sz));

    struct sockaddr_in dst;
    memset(&dst, 0, sizeof(dst));
    dst.sin_family = AF_INET;
    dst.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    dst.sin_port = htons(g_wg_port);
    if (connect(fd, (struct sockaddr *)&dst, sizeof(dst)) < 0) {
        close(fd);
        return -1;
    }
    set_nonblocking(fd);
    return fd;
}

static hydra_session_t *get_or_create_session(uint64_t sid) {
    time_t now = time(NULL);
    pthread_mutex_lock(&g_sessions_lock);

    for (int i = 0; i < MAX_SESSIONS; i++) {
        if (g_sessions[i].in_use && g_sessions[i].session_id == sid) {
            g_sessions[i].last_seen = now;
            g_sessions[i].refcount++;
            pthread_mutex_unlock(&g_sessions_lock);
            return &g_sessions[i];
        }
    }

    int slot = -1;
    int oldest = -1;
    time_t oldest_ts = now + 1;
    for (int i = 0; i < MAX_SESSIONS; i++) {
        if (!g_sessions[i].in_use) { slot = i; break; }
        /* Never evict a slot currently referenced by an active request thread */
        if (g_sessions[i].refcount == 0 && g_sessions[i].last_seen < oldest_ts) {
            oldest_ts = g_sessions[i].last_seen;
            oldest = i;
        }
    }
    if (slot < 0) slot = oldest;
    if (slot < 0) {
        pthread_mutex_unlock(&g_sessions_lock);
        return NULL;
    }

    hydra_session_t *s = &g_sessions[slot];
    int wg_fd = create_wg_socket();
    if (wg_fd < 0) {
        pthread_mutex_unlock(&g_sessions_lock);
        return NULL;
    }

    pthread_mutex_lock(&s->q_lock);
    if (s->in_use && s->wg_fd >= 0) {
        epoll_ctl(g_wg_epoll_fd, EPOLL_CTL_DEL, s->wg_fd, NULL);
        close(s->wg_fd);
        s->wg_fd = -1;
    }
    s->session_id = sid;
    s->wg_fd = wg_fd;
    s->last_seen = now;
    s->q_head = 0;
    s->q_tail = 0;
    s->q_count = 0;
    s->in_use = 1;
    s->refcount = 1;
    pthread_mutex_unlock(&s->q_lock);

    struct epoll_event ev;
    memset(&ev, 0, sizeof(ev));
    ev.events = EPOLLIN;
    ev.data.u32 = (uint32_t)slot;
    epoll_ctl(g_wg_epoll_fd, EPOLL_CTL_ADD, wg_fd, &ev);

    pthread_mutex_unlock(&g_sessions_lock);
    return s;
}

static void release_session(hydra_session_t *s) {
    if (!s) return;
    pthread_mutex_lock(&g_sessions_lock);
    if (s->refcount > 0) {
        s->refcount--;
    }
    pthread_mutex_unlock(&g_sessions_lock);
}

static void *wg_reader_thread(void *arg) {
    (void)arg;
    struct epoll_event events[64];
    uint8_t buf[MAX_WG_PKT];

    while (g_running) {
        int nfds = epoll_wait(g_wg_epoll_fd, events, 64, 250);
        if (nfds <= 0) continue;
        for (int i = 0; i < nfds; i++) {
            uint32_t idx = events[i].data.u32;
            if (idx >= MAX_SESSIONS) continue;
            hydra_session_t *s = &g_sessions[idx];

            for (;;) {
                /* Hold q_lock across non-blocking recv() so slot eviction can never close/reassign wg_fd underneath */
                pthread_mutex_lock(&s->q_lock);
                if (!s->in_use || s->wg_fd < 0) {
                    pthread_mutex_unlock(&s->q_lock);
                    break;
                }
                ssize_t n = recv(s->wg_fd, buf, sizeof(buf), MSG_DONTWAIT);
                if (n <= 0) {
                    pthread_mutex_unlock(&s->q_lock);
                    break;
                }
                if (s->q_count >= RX_QUEUE_CAP) {
                    /* Drop oldest packet to keep latency low */
                    s->q_head = (s->q_head + 1) % RX_QUEUE_CAP;
                    s->q_count--;
                }
                wg_pkt_slot_t *dst = &s->rx_q[s->q_tail];
                dst->len = (uint16_t)n;
                memcpy(dst->data, buf, (size_t)n);
                s->q_tail = (s->q_tail + 1) % RX_QUEUE_CAP;
                s->q_count++;
                pthread_cond_signal(&s->q_cond);
                pthread_mutex_unlock(&s->q_lock);
            }
        }
    }
    return NULL;
}

/* ==================== SSL Helpers & Decoy Response ==================== */
static int ssl_write_all(SSL *ssl, const uint8_t *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        int w = SSL_write(ssl, buf + off, (int)(len - off));
        if (w <= 0) return -1;
        off += (size_t)w;
    }
    return 0;
}

static void format_http_date(char *out, size_t cap) {
    time_t now = time(NULL);
    struct tm gmt;
    if (gmtime_r(&now, &gmt) != NULL &&
        strftime(out, cap, "%a, %d %b %Y %H:%M:%S GMT", &gmt) > 0) {
        return;
    }
    if (cap > 0) out[0] = '\0';
}

static void send_decoy_response(SSL *ssl, const char *req_path) {
    static const char html_home[] =
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">"
        "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">"
        "<title>Cloud Edge Status</title>"
        "<style>body{font-family:system-ui,-apple-system,sans-serif;background:#0f172a;color:#e2e8f0;"
        "display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0}"
        ".card{background:#1e293b;border:1px solid #334155;border-radius:12px;padding:28px 36px;max-width:460px}"
        "h1{font-size:18px;margin:0 0 8px}p{font-size:13px;color:#94a3b8;margin:0;line-height:1.5}"
        ".ok{color:#34d399;font-weight:600}</style></head><body><div class=\"card\">"
        "<h1>Edge Gateway <span class=\"ok\">Operational</span></h1>"
        "<p>All regional API endpoints and telemetry pipelines are operating normally.</p>"
        "</div></body></html>";

    static const char html_404[] =
        "<html><head><title>404 Not Found</title></head>"
        "<body><center><h1>404 Not Found</h1></center><hr><center>nginx/1.24.0</center></body></html>";

    int is_home = (req_path && (strcmp(req_path, "/") == 0 || strcmp(req_path, "/index.html") == 0 || strcmp(req_path, "/health") == 0));
    const char *body = is_home ? html_home : html_404;
    size_t body_len = strlen(body);

    char date_str[64];
    format_http_date(date_str, sizeof(date_str));

    char hdr[512];
    int hlen = snprintf(hdr, sizeof(hdr),
        "HTTP/1.1 %s\r\n"
        "Server: nginx/1.24.0\r\n"
        "Date: %s\r\n"
        "Content-Type: text/html; charset=utf-8\r\n"
        "Content-Length: %zu\r\n"
        "Cache-Control: public, max-age=300\r\n"
        "Connection: close\r\n\r\n",
        is_home ? "200 OK" : "404 Not Found",
        date_str,
        body_len);
    if (hlen > 0) {
        ssl_write_all(ssl, (const uint8_t *)hdr, (size_t)hlen);
        ssl_write_all(ssl, (const uint8_t *)body, body_len);
    }
}

static int extract_cookie_param(const char *headers, const char *key, char *out, size_t out_cap) {
    size_t key_len = strlen(key);
    const char *p = headers;
    while ((p = strstr(p, key)) != NULL) {
        if (p[key_len] == '=') {
            /* Check boundary before key */
            if (p == headers || p[-1] == ' ' || p[-1] == ';' || p[-1] == ':' || p[-1] == '\t') {
                const char *v = p + key_len + 1;
                size_t n = 0;
                while (v[n] && v[n] != ';' && v[n] != '\r' && v[n] != '\n' && v[n] != ' ' && n + 1 < out_cap) {
                    out[n] = v[n];
                    n++;
                }
                out[n] = '\0';
                return (int)n;
            }
        }
        p += key_len;
    }
    return -1;
}

static long parse_content_length(const char *headers) {
    const char *p = headers;
    while (*p) {
        if (strncasecmp(p, "Content-Length:", 15) == 0) {
            const char *v = p + 15;
            while (*v == ' ' || *v == '\t') v++;
            return strtol(v, NULL, 10);
        }
        const char *nl = strchr(p, '\n');
        if (!nl) break;
        p = nl + 1;
    }
    return 0;
}

#define HYDRA_KA_MAX_BYTES 10500
#define HYDRA_KA_MAX_REQS  16

static int parse_want_keep_alive(const char *headers) {
    const char *p = headers;
    while (*p) {
        if (strncasecmp(p, "Connection:", 11) == 0) {
            const char *v = p + 11;
            while (*v == ' ' || *v == '\t') v++;
            if (strncasecmp(v, "keep-alive", 10) == 0) return 1;
            if (strncasecmp(v, "close", 5) == 0) return 0;
        }
        const char *nl = strchr(p, '\n');
        if (!nl) break;
        p = nl + 1;
    }
    return 0;
}

typedef struct {
    int fd;
} client_arg_t;

static void *handle_client_thread(void *arg) {
    client_arg_t *ca = (client_arg_t *)arg;
    int fd = ca->fd;
    free(ca);

    int one = 1;
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
    struct timeval tv;
    tv.tv_sec = 8;
    tv.tv_usec = 0;
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    SSL *ssl = SSL_new(g_ssl_ctx);
    if (!ssl) {
        close(fd);
        goto done;
    }
    SSL_set_fd(ssl, fd);
    if (SSL_accept(ssl) <= 0) {
        SSL_free(ssl);
        close(fd);
        goto done;
    }

    char hdr_buf[MAX_HTTP_HDR + 1];
    size_t hdr_len = 0;
    size_t conn_wire_bytes = 0;
    int conn_reqs = 0;

    while (g_running) {
        uint64_t hdr_deadline = mono_ms() + 8000ULL;
        hdr_buf[hdr_len] = '\0';
        char *hdr_end = (hdr_len > 0) ? strstr(hdr_buf, "\r\n\r\n") : NULL;
        while (!hdr_end && hdr_len < MAX_HTTP_HDR) {
            if (mono_ms() > hdr_deadline) {
                hdr_end = NULL;
                break;
            }
            int r = SSL_read(ssl, hdr_buf + hdr_len, (int)(MAX_HTTP_HDR - hdr_len));
            if (r <= 0) break;
            hdr_len += (size_t)r;
            hdr_buf[hdr_len] = '\0';
            hdr_end = strstr(hdr_buf, "\r\n\r\n");
        }
        if (!hdr_end) {
            break;
        }

        size_t hdr_total = (size_t)(hdr_end - hdr_buf) + 4;
        /* Null-terminate headers temporarily while parsing header fields */
        char saved_ch = hdr_buf[hdr_total];
        hdr_buf[hdr_total] = '\0';

        char req_path[128] = "/";
        {
            const char *sp1 = strchr(hdr_buf, ' ');
            if (sp1) {
                sp1++;
                const char *sp2 = strchr(sp1, ' ');
                if (sp2 && sp2 > sp1) {
                    size_t plen = (size_t)(sp2 - sp1);
                    if (plen >= sizeof(req_path)) plen = sizeof(req_path) - 1;
                    memcpy(req_path, sp1, plen);
                    req_path[plen] = '\0';
                }
            }
        }

        long content_len = parse_content_length(hdr_buf);
        if (content_len < 0 || content_len > MAX_HTTP_BODY) {
            send_decoy_response(ssl, req_path);
            break;
        }

        /* Extract and validate _nv_sid cookie + enforce replay protection (prevents S2C nonce reuse & replay probing) */
        char sid_hex[80];
        int sid_hex_len = extract_cookie_param(hdr_buf, "_nv_sid", sid_hex, sizeof(sid_hex));
        uint8_t token[32];
        uint64_t session_id = 0, matched_slot = 0;
        uint64_t now_secs = (uint64_t)time(NULL);
        if (sid_hex_len != 64 ||
            parse_hex_bytes(sid_hex, token, 32) != 0 ||
            hydra_verify_token(token, now_secs, &session_id, &matched_slot) != 0 ||
            hydra_replay_check_and_insert(matched_slot, token + 8, now_secs) != 0) {
            send_decoy_response(ssl, req_path);
            break;
        }

        /* Parse optional rx budget (_nv_b), poll wait ms (_nv_w), and Keep-Alive intent */
        size_t rx_budget = 10240;
        char b_str[16];
        if (extract_cookie_param(hdr_buf, "_nv_b", b_str, sizeof(b_str)) > 0) {
            long bv = strtol(b_str, NULL, 10);
            if (bv >= 1500 && bv <= 58000) rx_budget = (size_t)bv;
        }
        int wait_ms = 45;
        char w_str[16];
        if (extract_cookie_param(hdr_buf, "_nv_w", w_str, sizeof(w_str)) > 0) {
            long wv = strtol(w_str, NULL, 10);
            if (wv >= 0 && wv <= 300) wait_ms = (int)wv;
        }
        int client_ka = parse_want_keep_alive(hdr_buf);
        hdr_buf[hdr_total] = saved_ch;

        /* Read remaining HTTP body (with total wall-clock Slowloris deadline) */
        uint8_t *body = NULL;
        size_t already = hdr_len - hdr_total;
        if (content_len > 0) {
            uint64_t body_deadline = mono_ms() + 15000ULL;
            body = (uint8_t *)malloc((size_t)content_len);
            if (!body) break;
            size_t copy_n = (already > (size_t)content_len) ? (size_t)content_len : already;
            if (copy_n > 0) memcpy(body, hdr_buf + hdr_total, copy_n);
            size_t got = copy_n;
            while (got < (size_t)content_len) {
                if (mono_ms() > body_deadline) break;
                int r = SSL_read(ssl, body + got, (int)((size_t)content_len - got));
                if (r <= 0) break;
                got += (size_t)r;
            }
            if (got < (size_t)content_len) {
                free(body);
                break;
            }
        }
        if (already > (size_t)content_len) {
            size_t leftover = already - (size_t)content_len;
            memmove(hdr_buf, hdr_buf + hdr_total + (size_t)content_len, leftover);
            hdr_len = leftover;
        } else {
            hdr_len = 0;
        }

        uint8_t c2s_key[32], s2c_key[32], c2s_nonce[12], s2c_nonce[12];
        hydra_derive_keys(matched_slot, token, c2s_key, s2c_key, c2s_nonce, s2c_nonce);

        hydra_session_t *sess = get_or_create_session(session_id);
        if (!sess) {
            free(body);
            break;
        }

        /* Decrypt & inject uplink WireGuard packets */
        if (content_len > 0) {
            int auth_ok = 0;
            uint8_t *pt = (uint8_t *)malloc((size_t)content_len);
            if (pt) {
                int pt_len = aead_decrypt(c2s_key, c2s_nonce, token, 16, body, (size_t)content_len, pt);
                if (pt_len >= 4) {
                    auth_ok = 1;
                    uint16_t pkt_count = load16_be(pt + 2);
                    size_t pos = 4;
                    for (uint16_t i = 0; i < pkt_count && pos + 2 <= (size_t)pt_len; i++) {
                        uint16_t plen = load16_be(pt + pos);
                        pos += 2;
                        if (plen == 0 || plen > MAX_WG_PKT || pos + plen > (size_t)pt_len) break;
                        pthread_mutex_lock(&sess->q_lock);
                        if (sess->in_use && sess->session_id == session_id && sess->wg_fd >= 0) {
                            (void)send(sess->wg_fd, pt + pos, plen, MSG_DONTWAIT);
                        }
                        pthread_mutex_unlock(&sess->q_lock);
                        pos += plen;
                    }
                }
                free(pt);
            }
            free(body);
            body = NULL;
            if (!auth_ok) {
                /* AEAD tampering: answer with decoy and abort */
                release_session(sess);
                send_decoy_response(ssl, req_path);
                break;
            }
        }

        /* Collect downlink WG packets from session queue up to rx_budget */
        size_t max_plain = (rx_budget > HYDRA_TAG_LEN + 64) ? (rx_budget - HYDRA_TAG_LEN) : 1500;
        if (max_plain > 60000) max_plain = 60000;

        uint8_t *resp_pt = (uint8_t *)malloc(max_plain + 128);
        uint8_t *resp_ct = (uint8_t *)malloc(max_plain + 128 + HYDRA_TAG_LEN);
        if (!resp_pt || !resp_ct) {
            release_session(sess);
            free(resp_pt);
            free(resp_ct);
            break;
        }

        size_t pos = 4;
        uint16_t out_cnt = 0;
        uint8_t has_more = 0;

        pthread_mutex_lock(&sess->q_lock);
        if (sess->session_id == session_id && sess->q_count == 0 && wait_ms > 0 && g_running) {
            struct timespec ts;
            clock_gettime(CLOCK_REALTIME, &ts);
            long add_ns = (long)wait_ms * 1000000L;
            ts.tv_sec += add_ns / 1000000000L;
            ts.tv_nsec += add_ns % 1000000000L;
            if (ts.tv_nsec >= 1000000000L) {
                ts.tv_sec++;
                ts.tv_nsec -= 1000000000L;
            }
            while (sess->session_id == session_id && sess->q_count == 0 && g_running) {
                int rc = pthread_cond_timedwait(&sess->q_cond, &sess->q_lock, &ts);
                if (rc == ETIMEDOUT) break;
                if (rc != 0 && rc != EINTR) break;
            }
        }

        /* Brief 2ms coalescing wait ONLY when single large packet (>240B) arrived; never delay pings/ACKs */
        if (sess->session_id == session_id && sess->q_count == 1 && wait_ms > 0 && sess->rx_q[sess->q_head].len >= 240) {
            struct timespec ts;
            clock_gettime(CLOCK_REALTIME, &ts);
            ts.tv_nsec += 2000000L;
            if (ts.tv_nsec >= 1000000000L) {
                ts.tv_sec++;
                ts.tv_nsec -= 1000000000L;
            }
            pthread_cond_timedwait(&sess->q_cond, &sess->q_lock, &ts);
        }

        while (sess->session_id == session_id && sess->q_count > 0 && out_cnt < 64) {
            wg_pkt_slot_t *pkt = &sess->rx_q[sess->q_head];
            size_t need = 2 + (size_t)pkt->len;
            if (out_cnt > 0 && pos + need > max_plain) {
                break;
            }
            if (pos + need > max_plain + 64) {
                if (out_cnt == 0) {
                    /* Drop unsendably oversized head packet instead of deadlocking rx_q forever */
                    sess->q_head = (sess->q_head + 1) % RX_QUEUE_CAP;
                    sess->q_count--;
                    continue;
                }
                break;
            }
            store16_be(resp_pt + pos, pkt->len);
            pos += 2;
            memcpy(resp_pt + pos, pkt->data, pkt->len);
            pos += pkt->len;
            sess->q_head = (sess->q_head + 1) % RX_QUEUE_CAP;
            sess->q_count--;
            out_cnt++;
        }
        if (sess->session_id == session_id && sess->q_count > 0) has_more = 1;
        pthread_mutex_unlock(&sess->q_lock);
        release_session(sess);

        /* Random small padding from keybook corpus (8..40 bytes) to obscure frame sizes */
        uint8_t pad_len = (uint8_t)(8 + (token[15] % 33));
        if (pos + pad_len > max_plain) {
            pad_len = (pos < max_plain) ? (uint8_t)(max_plain - pos) : 0;
        }
        resp_pt[0] = has_more ? 0x01 : 0x00;
        resp_pt[1] = pad_len;
        store16_be(resp_pt + 2, out_cnt);
        if (pad_len > 0) {
            size_t coff = ((size_t)token[12] << 8) | (size_t)token[13];
            kb_copy_corpus(coff, resp_pt + pos, pad_len);
            pos += pad_len;
        }

        aead_encrypt(s2c_key, s2c_nonce, token, 16, resp_pt, pos, resp_ct);
        size_t ct_total = pos + HYDRA_TAG_LEN;

        conn_reqs++;
        size_t est_wire = conn_wire_bytes + hdr_total + (size_t)content_len + 220 + ct_total;
        int can_ka = client_ka &&
                     (conn_reqs < HYDRA_KA_MAX_REQS) &&
                     (est_wire + 2600 <= HYDRA_KA_MAX_BYTES);

        char date_str[64];
        format_http_date(date_str, sizeof(date_str));
        char resp_hdr[320];
        int rh_len = snprintf(resp_hdr, sizeof(resp_hdr),
            "HTTP/1.1 200 OK\r\n"
            "Server: nginx/1.24.0\r\n"
            "Date: %s\r\n"
            "Content-Type: application/octet-stream\r\n"
            "Cache-Control: no-store\r\n"
            "Content-Length: %zu\r\n"
            "Connection: %s\r\n\r\n",
            date_str,
            ct_total,
            can_ka ? "keep-alive" : "close");

        int write_ok = 0;
        if (rh_len > 0) {
            if (ssl_write_all(ssl, (const uint8_t *)resp_hdr, (size_t)rh_len) == 0 &&
                ssl_write_all(ssl, resp_ct, ct_total) == 0) {
                write_ok = 1;
                conn_wire_bytes += hdr_total + (size_t)content_len + (size_t)rh_len + ct_total;
            }
        }

        free(resp_pt);
        free(resp_ct);
        if (!write_ok || !can_ka) {
            break;
        }
    }

    SSL_shutdown(ssl);
    SSL_free(ssl);
    close(fd);

done:
    pthread_mutex_lock(&g_conn_cnt_lock);
    if (g_active_conns > 0) g_active_conns--;
    pthread_mutex_unlock(&g_conn_cnt_lock);
    return NULL;
}

static int create_dual_stack_listener(uint16_t port) {
    int fd = socket(AF_INET6, SOCK_STREAM, 0);
    if (fd >= 0) {
        int one = 1, zero = 0;
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
        setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &zero, sizeof(zero));
        struct sockaddr_in6 addr6;
        memset(&addr6, 0, sizeof(addr6));
        addr6.sin6_family = AF_INET6;
        addr6.sin6_addr = in6addr_any;
        addr6.sin6_port = htons(port);
        if (bind(fd, (struct sockaddr *)&addr6, sizeof(addr6)) == 0 && listen(fd, 256) == 0) {
            return fd;
        }
        close(fd);
    }

    /* Fallback to IPv4-only if IPv6 disabled in kernel */
    fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    int one = 1;
    setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));
    struct sockaddr_in addr4;
    memset(&addr4, 0, sizeof(addr4));
    addr4.sin_family = AF_INET;
    addr4.sin_addr.s_addr = htonl(INADDR_ANY);
    addr4.sin_port = htons(port);
    if (bind(fd, (struct sockaddr *)&addr4, sizeof(addr4)) != 0 || listen(fd, 256) != 0) {
        close(fd);
        return -1;
    }
    return fd;
}

int main(int argc, char **argv) {
    if (argc < 6) {
        fprintf(stderr, "Usage: %s <listen_port> <wg_upstream_port> <keybook.nvkey> <cert.pem> <key.pem>\n", argv[0]);
        return 1;
    }
    uint16_t listen_port = (uint16_t)atoi(argv[1]);
    g_wg_port = (uint16_t)atoi(argv[2]);
    const char *kb_path = argv[3];
    const char *cert_path = argv[4];
    const char *key_path = argv[5];

    FILE *f = fopen(kb_path, "rb");
    if (!f || fread(g_keybook, 1, ENIGMA_KEYBOOK_LEN, f) != ENIGMA_KEYBOOK_LEN) {
        fprintf(stderr, "Failed to read 16384-byte keybook %s\n", kb_path);
        if (f) fclose(f);
        return 1;
    }
    fclose(f);
    if (memcmp(g_keybook, "NVENIGMA_KEY_V1\0", 16) != 0) {
        fprintf(stderr, "Invalid keybook magic\n");
        return 1;
    }

    signal(SIGPIPE, SIG_IGN);
    signal(SIGINT, handle_sig);
    signal(SIGTERM, handle_sig);

    SSL_library_init();
    OpenSSL_add_all_algorithms();
    SSL_load_error_strings();

    g_ssl_ctx = SSL_CTX_new(TLS_server_method());
    if (!g_ssl_ctx) {
        fprintf(stderr, "SSL_CTX_new failed\n");
        return 1;
    }
    SSL_CTX_set_min_proto_version(g_ssl_ctx, TLS1_2_VERSION);
    SSL_CTX_set_session_cache_mode(g_ssl_ctx, SSL_SESS_CACHE_SERVER);
    SSL_CTX_sess_set_cache_size(g_ssl_ctx, 2048);

    if (SSL_CTX_use_certificate_file(g_ssl_ctx, cert_path, SSL_FILETYPE_PEM) <= 0 ||
        SSL_CTX_use_PrivateKey_file(g_ssl_ctx, key_path, SSL_FILETYPE_PEM) <= 0) {
        fprintf(stderr, "Failed to load TLS cert/key: %s / %s\n", cert_path, key_path);
        ERR_print_errors_fp(stderr);
        return 1;
    }

    for (int i = 0; i < MAX_SESSIONS; i++) {
        memset(&g_sessions[i], 0, sizeof(hydra_session_t));
        g_sessions[i].wg_fd = -1;
        pthread_mutex_init(&g_sessions[i].q_lock, NULL);
        pthread_cond_init(&g_sessions[i].q_cond, NULL);
    }

    g_wg_epoll_fd = epoll_create1(0);
    if (g_wg_epoll_fd < 0) {
        perror("epoll_create1");
        return 1;
    }

    pthread_t wg_tid;
    if (pthread_create(&wg_tid, NULL, wg_reader_thread, NULL) != 0) {
        perror("pthread_create wg_reader");
        return 1;
    }

    int listen_fd = create_dual_stack_listener(listen_port);
    if (listen_fd < 0) {
        perror("listen");
        return 1;
    }

    fprintf(stdout, "[Hydra v2] Listening on [::]:%u (dual-stack TLS 1.3) -> WG 127.0.0.1:%u\n",
            (unsigned)listen_port, (unsigned)g_wg_port);
    fflush(stdout);

    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&attr, 256 * 1024);

    while (g_running) {
        struct sockaddr_storage cli;
        socklen_t clilen = sizeof(cli);
        int cfd = accept(listen_fd, (struct sockaddr *)&cli, &clilen);
        if (cfd < 0) {
            if (errno == EINTR) continue;
            struct timespec sl = {0, 5000000};
            nanosleep(&sl, NULL);
            continue;
        }

        pthread_mutex_lock(&g_conn_cnt_lock);
        if (g_active_conns >= MAX_ACTIVE_CONNS) {
            pthread_mutex_unlock(&g_conn_cnt_lock);
            close(cfd);
            continue;
        }
        g_active_conns++;
        pthread_mutex_unlock(&g_conn_cnt_lock);

        client_arg_t *ca = (client_arg_t *)malloc(sizeof(client_arg_t));
        if (!ca) {
            pthread_mutex_lock(&g_conn_cnt_lock);
            g_active_conns--;
            pthread_mutex_unlock(&g_conn_cnt_lock);
            close(cfd);
            continue;
        }
        ca->fd = cfd;
        pthread_t tid;
        if (pthread_create(&tid, &attr, handle_client_thread, ca) != 0) {
            free(ca);
            pthread_mutex_lock(&g_conn_cnt_lock);
            g_active_conns--;
            pthread_mutex_unlock(&g_conn_cnt_lock);
            close(cfd);
        }
    }

    close(listen_fd);
    SSL_CTX_free(g_ssl_ctx);
    return 0;
}

#else /* HYDRA_SELF_TEST */
int main(int argc, char **argv) {
    if (argc < 5) {
        fprintf(stderr, "Usage: %s <keybook> <token_hex> <now_secs> <c2s_ct_file> <s2c_out_file>\n", argv[0]);
        return 1;
    }
    FILE *f = fopen(argv[1], "rb");
    if (!f || fread(g_keybook, 1, ENIGMA_KEYBOOK_LEN, f) != ENIGMA_KEYBOOK_LEN) return 2;
    fclose(f);
    uint8_t token[32];
    if (parse_hex_bytes(argv[2], token, 32) != 0) return 3;
    uint64_t now_secs = strtoull(argv[3], NULL, 10);
    uint64_t sid = 0, slot = 0;
    if (hydra_verify_token(token, now_secs, &sid, &slot) != 0) {
        fprintf(stderr, "Token verify failed\n");
        return 4;
    }
    uint8_t c2s_key[32], s2c_key[32], c2s_nonce[12], s2c_nonce[12];
    hydra_derive_keys(slot, token, c2s_key, s2c_key, c2s_nonce, s2c_nonce);

    FILE *cf = fopen(argv[4], "rb");
    if (!cf) return 5;
    uint8_t ct[4096], pt[4096];
    size_t clen = fread(ct, 1, sizeof(ct), cf);
    fclose(cf);
    int pt_len = aead_decrypt(c2s_key, c2s_nonce, token, 16, ct, clen, pt);
    if (pt_len < 4) {
        fprintf(stderr, "AEAD decrypt failed\n");
        return 6;
    }
    /* Re-encrypt the same plaintext as S2C response */
    uint8_t out_ct[4096];
    aead_encrypt(s2c_key, s2c_nonce, token, 16, pt, (size_t)pt_len, out_ct);
    FILE *of = fopen(argv[5], "wb");
    if (!of) return 7;
    fwrite(out_ct, 1, (size_t)pt_len + HYDRA_TAG_LEN, of);
    fclose(of);
    printf("HYDRA_C_OK sid=%016llx pt_len=%d\n", (unsigned long long)sid, pt_len);
    return 0;
}
#endif
