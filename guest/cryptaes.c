/*
 * 暗号のサービスの AES の鍵 (PROV_RSA_AES の CryptDeriveKey・CryptEncrypt・CryptDecrypt・CryptGetKeyParam・CryptSetKeyParam)。
 * ハッシュから作る鍵、詰め物と連鎖、断る呼び方の答えと最後のエラー (前に 1234 にする) を書く。
 */
#include "out.h"

typedef __UINTPTR_TYPE__ HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT prov, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(HCRYPT hash, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptDeriveKey(HCRYPT prov, DWORD alg, HCRYPT hash, DWORD flags, HCRYPT *key);
IMPORT BOOL WINAPI CryptEncrypt(HCRYPT key, HCRYPT hash, BOOL final, DWORD flags, unsigned char *data, DWORD *size, DWORD room);
IMPORT BOOL WINAPI CryptDecrypt(HCRYPT key, HCRYPT hash, BOOL final, DWORD flags, unsigned char *data, DWORD *size);
IMPORT BOOL WINAPI CryptGetKeyParam(HCRYPT key, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyKey(HCRYPT key);
IMPORT BOOL WINAPI CryptSetKeyParam(HCRYPT key, DWORD param, const unsigned char *data, DWORD flags);

#define MARK 1234u
#define PROV_RSA_AES 24u
#define CRYPT_VERIFYCONTEXT 0xF0000000u
#define CALG_MD5 0x8003u
#define CALG_SHA1 0x8004u
#define CALG_SHA256 0x800cu
#define CALG_AES_128 0x660eu
#define CALG_AES_192 0x660fu
#define CALG_AES_256 0x6610u

static void answer(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
}

static void shown(const char *name, BOOL got) {
    answer(name, got);
    put("\r\n");
}

static void bytes(const unsigned char *data, DWORD size) {
    DWORD i;
    put(" data=");
    for (i = 0; i < size; i++) {
        static const char digits[] = "0123456789abcdef";
        char text[3];
        text[0] = digits[data[i] >> 4];
        text[1] = digits[data[i] & 15];
        text[2] = 0;
        put(text);
    }
}

static HCRYPT prov;

static HCRYPT hashed(DWORD alg) {
    HCRYPT hash = 0;
    CryptCreateHash(prov, alg, 0, 0, &hash);
    CryptHashData(hash, (const unsigned char *)"password", 8, 0);
    return hash;
}

static HCRYPT derive(const char *name, DWORD alg, DWORD hash_alg, DWORD flags) {
    HCRYPT hash = hashed(hash_alg);
    HCRYPT key = 0xEEEEEEEEu;
    SetLastError(MARK);
    answer(name, CryptDeriveKey(prov, alg, hash, flags, &key));
    put(" key=");
    put_hex(key == 0 ? 0u : (key == 0xEEEEEEEEu ? 2u : 1u));
    put("\r\n");
    CryptDestroyHash(hash);
    return key == 0xEEEEEEEEu ? 0 : key;
}

static void param(const char *name, HCRYPT key, DWORD which) {
    unsigned char data[32];
    DWORD size = 32;
    DWORD i;
    for (i = 0; i < 32; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    answer(name, CryptGetKeyParam(key, which, data, &size, 0));
    put(" size=");
    put_hex(size);
    bytes(data, 20);
    put("\r\n");
}

static void fill64(unsigned char *data) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        data[i] = (unsigned char)(i * 5 + 1);
    }
}

static DWORD encrypt(const char *name, HCRYPT key, HCRYPT hash, BOOL final, DWORD length, DWORD room, unsigned char *data) {
    DWORD size = length;
    SetLastError(MARK);
    answer(name, CryptEncrypt(key, hash, final, 0, data, &size, room));
    put(" size=");
    put_hex(size);
    if (data != NULL) {
        bytes(data, 48);
    }
    put("\r\n");
    return size;
}

static void decrypt(const char *name, HCRYPT key, BOOL final, DWORD length, unsigned char *data) {
    DWORD size = length;
    SetLastError(MARK);
    answer(name, CryptDecrypt(key, 0, final, 0, data, &size));
    put(" size=");
    put_hex(size);
    bytes(data, 48);
    put("\r\n");
}

static void lengths(HCRYPT key) {
    static const DWORD sizes[] = {0, 1, 15, 16, 17, 32, 33};
    unsigned char data[64];
    int i;
    for (i = 0; i < 7; i++) {
        DWORD made;
        fill64(data);
        put("length ");
        put_hex(sizes[i]);
        put("\r\n");
        made = encrypt(" encrypt", key, 0, 1, sizes[i], 64, data);
        decrypt(" decrypt", key, 1, made, data);
    }
}

static void chained(HCRYPT key) {
    unsigned char data[64];
    fill64(data);
    encrypt("chain.first", key, 0, 0, 16, 64, data);
    fill64(data);
    encrypt("chain.second", key, 0, 0, 32, 64, data);
    fill64(data);
    encrypt("chain.odd", key, 0, 0, 5, 64, data);
    fill64(data);
    encrypt("chain.last", key, 0, 1, 5, 64, data);
    fill64(data);
    encrypt("chain.after", key, 0, 1, 16, 64, data);
    fill64(data);
    decrypt("chain.decrypt.first", key, 0, 32, data);
    decrypt("chain.decrypt.odd", key, 0, 5, data);
    fill64(data);
    decrypt("chain.decrypt.zero", key, 0, 0, data);
    fill64(data);
    decrypt("chain.decrypt.more", key, 0, 16, data);
    fill64(data);
    decrypt("chain.decrypt.bad", key, 1, 16, data);
    fill64(data);
    decrypt("chain.decrypt.after", key, 0, 16, data);
    fill64(data);
    encrypt("room.size", key, 0, 1, 16, 0, NULL);
    encrypt("room.size.middle", key, 0, 0, 5, 0, NULL);
    encrypt("room.short", key, 0, 1, 16, 31, data);
    encrypt("room.short.middle", key, 0, 0, 16, 15, data);
    encrypt("room.fits", key, 0, 1, 16, 32, data);
    fill64(data);
    decrypt("decrypt.length.zero", key, 1, 0, data);
    decrypt("decrypt.length.odd", key, 1, 17, data);
    decrypt("decrypt.length.odd.middle", key, 0, 17, data);
}

static void hashes(HCRYPT key) {
    unsigned char data[64], value[32];
    DWORD size = 32;
    HCRYPT hash = 0;
    CryptCreateHash(prov, CALG_SHA256, 0, 0, &hash);
    fill64(data);
    encrypt("hash.encrypt", key, hash, 1, 20, 64, data);
    SetLastError(MARK);
    answer("hash.value", CryptGetHashParam(hash, 2, value, &size, 0));
    bytes(value, 32);
    put("\r\n");
    CryptDestroyHash(hash);
}

static void settings(HCRYPT key) {
    static const unsigned char iv[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static const DWORD modes[] = {1, 2, 3, 4, 5, 6};
    static const DWORD paddings[] = {1, 2, 3};
    unsigned char data[64];
    int i;
    SetLastError(MARK);
    shown("set.iv", CryptSetKeyParam(key, 1, iv, 0));
    param("get.iv", key, 1);
    fill64(data);
    encrypt("set.iv.first", key, 0, 0, 16, 64, data);
    fill64(data);
    encrypt("set.iv.last", key, 0, 1, 16, 64, data);
    fill64(data);
    encrypt("set.iv.again", key, 0, 1, 16, 64, data);
    for (i = 0; i < 6; i++) {
        put("mode ");
        put_hex(modes[i]);
        put("\r\n");
        SetLastError(MARK);
        shown(" set", CryptSetKeyParam(key, 4, (const unsigned char *)&modes[i], 0));
        fill64(data);
        encrypt(" first", key, 0, 0, 16, 64, data);
        fill64(data);
        encrypt(" last", key, 0, 1, 5, 64, data);
        decrypt(" back", key, 1, 5, data);
    }
    for (i = 0; i < 3; i++) {
        put("padding ");
        put_hex(paddings[i]);
        put("\r\n");
        SetLastError(MARK);
        shown(" set", CryptSetKeyParam(key, 3, (const unsigned char *)&paddings[i], 0));
    }
    SetLastError(MARK);
    shown("set.flags", CryptSetKeyParam(key, 1, iv, 1));
    SetLastError(MARK);
    shown("set.unknown", CryptSetKeyParam(key, 0x1000, iv, 0));
    SetLastError(MARK);
    shown("set.null", CryptSetKeyParam(key, 1, NULL, 0));
}

static const unsigned char bad_zero[] = {0x65,0x2f,0xf9,0x29,0xdd,0xaf,0xea,0x7f,0x77,0x12,0xb9,0x29,0xea,0x31,0xe3,0x85};
static const unsigned char bad_over[] = {0x99,0x4d,0xe4,0xaf,0x63,0x78,0x39,0x0c,0x45,0x9d,0x7e,0x55,0x85,0x56,0x2a,0xc8};
static const unsigned char bad_big[] = {0x73,0xc4,0xcf,0xad,0x0b,0xa5,0x44,0xdf,0x8c,0x04,0x3c,0x50,0xc0,0xd6,0x02,0x29};
static const unsigned char bad_mismatch[] = {0xfc,0x64,0xa6,0xf3,0x14,0x8c,0xd9,0x5d,0xc8,0xee,0xa0,0x1d,0x82,0x41,0x44,0x56};
static const unsigned char bad_full[] = {0xbb,0xae,0xb9,0x48,0xc0,0x3e,0x03,0xe3,0x03,0xd9,0xb9,0xbd,0x1f,0x0f,0xa7,0x08};
static const unsigned char bad_ff[] = {0xab,0x8e,0x3f,0xab,0x39,0x2f,0x07,0x9e,0xa9,0x6f,0x9a,0x77,0x16,0x13,0xef,0x87};
static const unsigned char bad_two[] = {0x4d,0xa8,0x99,0xad,0x91,0x83,0x6c,0x1f,0x9c,0x3e,0x51,0x89,0xc6,0x7e,0x40,0xc1,0x63,0x62,0xf5,0x43,0x74,0xaa,0x0e,0xd1,0x9a,0x6d,0xac,0xa9,0x5b,0xa1,0x32,0xcb};

/* 詰め物の崩れた暗号文 (鍵は SHA1 の AES-128) を復号して、書かれる大きさと中身を見る。 */
static void padded(HCRYPT key, const char *name, const unsigned char *cipher, DWORD length) {
    unsigned char data[64];
    DWORD i;
    for (i = 0; i < 64; i++) {
        data[i] = i < length ? cipher[i] : 0xAA;
    }
    decrypt(name, key, 1, length, data);
}

static void rest(void) {
    static const DWORD flags[] = {0, 4, 0x10, 0x400, 0x00800004u};
    static const DWORD modes[] = {2, 4};
    unsigned char data[64];
    HCRYPT key, other = 0;
    int i;
    key = derive("pad.derive", CALG_AES_128, CALG_SHA1, 0);
    padded(key, "pad.zero", bad_zero, sizeof(bad_zero));
    padded(key, "pad.over", bad_over, sizeof(bad_over));
    padded(key, "pad.big", bad_big, sizeof(bad_big));
    padded(key, "pad.mismatch", bad_mismatch, sizeof(bad_mismatch));
    padded(key, "pad.full", bad_full, sizeof(bad_full));
    padded(key, "pad.ff", bad_ff, sizeof(bad_ff));
    padded(key, "pad.two", bad_two, sizeof(bad_two));
    CryptDestroyKey(key);
    for (i = 0; i < 5; i++) {
        put("flags ");
        put_hex(flags[i]);
        put("\r\n");
        key = derive(" derive", CALG_AES_128, CALG_SHA1, flags[i]);
        fill64(data);
        encrypt(" encrypt", key, 0, 1, 20, 64, data);
        param(" salt", key, 2);
        param(" permissions", key, 6);
        CryptDestroyKey(key);
    }
    for (i = 0; i < 2; i++) {
        put("blocks ");
        put_hex(modes[i]);
        put("\r\n");
        key = derive(" derive", CALG_AES_128, CALG_SHA1, 0);
        SetLastError(MARK);
        shown(" set", CryptSetKeyParam(key, 4, (const unsigned char *)&modes[i], 0));
        param(" mode", key, 4);
        fill64(data);
        encrypt(" first", key, 0, 0, 16, 64, data);
        fill64(data);
        encrypt(" last", key, 0, 1, 16, 64, data);
        decrypt(" back", key, 1, 32, data);
        fill64(data);
        encrypt(" whole", key, 0, 1, 20, 64, data);
        decrypt(" again", key, 1, 32, data);
        CryptDestroyKey(key);
    }
    key = derive("provider.rc4", 0x6801, CALG_SHA1, 0);
    fill64(data);
    encrypt(" encrypt", key, 0, 1, 20, 64, data);
    param(" keylen", key, 9);
    CryptDestroyKey(key);
    SetLastError(MARK);
    shown("full.acquire", CryptAcquireContextW(&other, 0, 0, 1, CRYPT_VERIFYCONTEXT));
    {
        HCRYPT hash = 0, made = 0xEEEEEEEEu;
        CryptCreateHash(other, CALG_SHA1, 0, 0, &hash);
        SetLastError(MARK);
        answer("full.derive", CryptDeriveKey(other, CALG_AES_128, hash, 0, &made));
        put(" key=");
        put_hex(made == 0 ? 0u : (made == 0xEEEEEEEEu ? 2u : 1u));
        put("\r\n");
        SetLastError(MARK);
        answer("full.hash", CryptDeriveKey(prov, CALG_AES_128, hash, 0, &made));
        put(" key=");
        put_hex(made == 0 ? 0u : (made == 0xEEEEEEEEu ? 2u : 1u));
        put("\r\n");
        CryptDestroyHash(hash);
    }
    CryptReleaseContext(other, 0);
}

/* 暗号化と復号の連鎖が別々か、途中で何が連鎖を戻すか、CFB の復号の長さと、復号がハッシュに足す物を見る。 */
static void mixed(void) {
    static const unsigned char iv[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static const DWORD cfb = 4, ecb = 2;
    static const DWORD longer[] = {0x800du, 0x800eu};
    int i;
    unsigned char data[64], value[32];
    DWORD size;
    HCRYPT hash = 0;
    HCRYPT key = derive("mixed.derive", CALG_AES_128, CALG_SHA1, 0);
    fill64(data);
    encrypt("mixed.encrypt.1", key, 0, 0, 16, 64, data);
    fill64(data);
    decrypt("mixed.decrypt.1", key, 0, 16, data);
    fill64(data);
    encrypt("mixed.encrypt.2", key, 0, 0, 16, 64, data);
    fill64(data);
    decrypt("mixed.decrypt.2", key, 0, 16, data);
    fill64(data);
    encrypt("mixed.query", key, 0, 1, 16, 0, NULL);
    encrypt("mixed.short", key, 0, 1, 16, 31, data);
    encrypt("mixed.encrypt.3", key, 0, 0, 16, 64, data);
    fill64(data);
    SetLastError(MARK);
    shown("mixed.set.iv", CryptSetKeyParam(key, 1, iv, 0));
    encrypt("mixed.encrypt.4", key, 0, 0, 16, 64, data);
    fill64(data);
    decrypt("mixed.decrypt.3", key, 0, 16, data);
    SetLastError(MARK);
    shown("mixed.set.mode", CryptSetKeyParam(key, 4, (const unsigned char *)&ecb, 0));
    SetLastError(MARK);
    shown("mixed.set.cbc", CryptSetKeyParam(key, 4, (const unsigned char *)&(const DWORD){1}, 0));
    fill64(data);
    encrypt("mixed.encrypt.5", key, 0, 1, 16, 64, data);
    fill64(data);
    decrypt("mixed.decrypt.4", key, 1, 16, data);
    CryptDestroyKey(key);

    key = derive("cfb.derive", CALG_AES_128, CALG_SHA1, 0);
    SetLastError(MARK);
    shown("cfb.set", CryptSetKeyParam(key, 4, (const unsigned char *)&cfb, 0));
    fill64(data);
    decrypt("cfb.decrypt.five.middle", key, 0, 5, data);
    fill64(data);
    decrypt("cfb.decrypt.five", key, 1, 5, data);
    fill64(data);
    decrypt("cfb.decrypt.seventeen", key, 1, 17, data);
    fill64(data);
    encrypt("cfb.encrypt.five", key, 0, 0, 5, 64, data);
    fill64(data);
    decrypt("cfb.decrypt.zero", key, 1, 0, data);
    fill64(data);
    decrypt("cfb.decrypt.first", key, 0, 16, data);
    fill64(data);
    decrypt("cfb.decrypt.bad", key, 1, 16, data);
    fill64(data);
    decrypt("cfb.decrypt.after", key, 0, 16, data);
    CryptDestroyKey(key);

    key = derive("hash.derive", CALG_AES_128, CALG_SHA1, 0);
    CryptCreateHash(prov, CALG_SHA256, 0, 0, &hash);
    fill64(data);
    encrypt("hash.decrypt.make", key, 0, 1, 20, 64, data);
    size = 32;
    SetLastError(MARK);
    answer("hash.decrypt", CryptDecrypt(key, hash, 1, 0, data, &size));
    put(" size=");
    put_hex(size);
    put("\r\n");
    size = 32;
    SetLastError(MARK);
    answer("hash.decrypt.value", CryptGetHashParam(hash, 2, value, &size, 0));
    bytes(value, 32);
    put("\r\n");
    CryptDestroyHash(hash);
    CryptDestroyKey(key);

    key = derive("export.derive", CALG_AES_256, CALG_SHA1, 1);
    param("export.permissions", key, 6);
    param("export.keylen", key, 9);
    param("export.algid", key, 7);
    CryptDestroyKey(key);
    for (i = 0; i < 2; i++) {
        put("long ");
        put_hex(longer[i]);
        put("\r\n");
        key = derive(" derive", CALG_AES_256, longer[i], 0);
        fill64(data);
        encrypt(" encrypt", key, 0, 1, 20, 64, data);
        CryptDestroyKey(key);
    }
}

/* 断る呼び方と大きさの問い合わせが連鎖を戻すかと、塊の倍数でない長さの CFB の最後の塊を見る。 */
static void resets(void) {
    static const unsigned char one[] = {0xf0,0x2b,0xb3,0x98,0xd7,0xa9,0x4e,0x94,0x64,0xed,0x8c,0xbf,0x38,0x64,0xe9,0xe9,0x89};
    static const unsigned char two[] = {0xf0,0x2b,0xb3,0x98,0xd7,0xa9,0x4e,0x94,0x64,0xed,0x8c,0xbf,0x38,0x64,0xe9,0xa7,0xaf};
    static const DWORD cfb = 4;
    unsigned char data[64];
    HCRYPT key = derive("reset.derive", CALG_AES_128, CALG_SHA1, 0);
    fill64(data);
    encrypt("reset.query.before", key, 0, 0, 16, 64, data);
    encrypt("reset.query", key, 0, 1, 16, 0, NULL);
    fill64(data);
    encrypt("reset.query.after", key, 0, 0, 16, 64, data);
    fill64(data);
    encrypt("reset.short", key, 0, 1, 16, 31, data);
    encrypt("reset.short.after", key, 0, 0, 16, 64, data);
    fill64(data);
    encrypt("reset.query.middle", key, 0, 0, 16, 0, NULL);
    encrypt("reset.short.middle", key, 0, 0, 16, 15, data);
    encrypt("reset.odd", key, 0, 0, 5, 64, data);
    encrypt("reset.middle.after", key, 0, 0, 16, 64, data);
    fill64(data);
    decrypt("reset.decrypt.before", key, 0, 16, data);
    fill64(data);
    decrypt("reset.decrypt.odd", key, 1, 17, data);
    decrypt("reset.decrypt.odd.after", key, 0, 16, data);
    fill64(data);
    decrypt("reset.decrypt.zero", key, 1, 0, data);
    decrypt("reset.decrypt.zero.after", key, 0, 16, data);
    CryptDestroyKey(key);

    key = derive("reset.cfb.derive", CALG_AES_128, CALG_SHA1, 0);
    CryptSetKeyParam(key, 4, (const unsigned char *)&cfb, 0);
    fill64(data);
    decrypt("reset.cfb.before", key, 0, 16, data);
    fill64(data);
    decrypt("reset.cfb.one", key, 1, 1, data);
    decrypt("reset.cfb.fifteen", key, 1, 15, data);
    decrypt("reset.cfb.after", key, 0, 16, data);
    CryptDestroyKey(key);

    key = derive("reset.valid.derive", CALG_AES_128, CALG_SHA1, 0);
    CryptSetKeyParam(key, 4, (const unsigned char *)&cfb, 0);
    padded(key, "reset.valid.one", one, sizeof(one));
    padded(key, "reset.valid.two", two, sizeof(two));
    CryptDestroyKey(key);
}

void entry(void) {
    static const DWORD algorithms[] = {CALG_AES_128, CALG_AES_192, CALG_AES_256};
    static const DWORD digests[] = {CALG_MD5, CALG_SHA1, CALG_SHA256};
    static const DWORD params[] = {1, 2, 3, 4, 6, 7, 8, 9, 11, 19, 0x1000};
    int a, h, i;
    HCRYPT key;
    out = GetStdHandle((DWORD)-11);
    SetLastError(MARK);
    shown("acquire", CryptAcquireContextW(&prov, 0, 0, PROV_RSA_AES, CRYPT_VERIFYCONTEXT));
    for (a = 0; a < 3; a++) {
        for (h = 0; h < 3; h++) {
            unsigned char data[64];
            put("key ");
            put_hex(algorithms[a]);
            put(" ");
            put_hex(digests[h]);
            put("\r\n");
            key = derive(" derive", algorithms[a], digests[h], 0);
            fill64(data);
            encrypt(" encrypt", key, 0, 1, 20, 64, data);
            CryptDestroyKey(key);
        }
    }
    key = derive("params.derive", CALG_AES_128, CALG_SHA1, 0);
    for (i = 0; i < 11; i++) {
        put("param ");
        put_hex(params[i]);
        put("\r\n");
        param(" get", key, params[i]);
    }
    lengths(key);
    chained(key);
    hashes(key);
    settings(key);
    CryptDestroyKey(key);
    derive("flags.exportable", CALG_AES_128, CALG_SHA1, 1);
    derive("flags.salt", CALG_AES_128, CALG_SHA1, 4);
    derive("flags.nosalt", CALG_AES_128, CALG_SHA1, 0x10);
    derive("flags.bits", CALG_AES_128, CALG_SHA1, 0x00800000u);
    derive("flags.bits.other", CALG_AES_128, CALG_SHA1, 0x01000000u);
    derive("flags.bits.256", CALG_AES_256, CALG_SHA256, 0x01000000u);
    derive("flags.server", CALG_AES_128, CALG_SHA1, 0x400);
    derive("flags.unknown", CALG_AES_128, CALG_SHA1, 2);
    rest();
    mixed();
    resets();
    CryptReleaseContext(prov, 0);
    put("cryptaes: end\r\n");
    ExitProcess(42);
}
