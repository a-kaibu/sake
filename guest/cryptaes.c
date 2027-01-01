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
    CryptReleaseContext(prov, 0);
    put("cryptaes: end\r\n");
    ExitProcess(42);
}
