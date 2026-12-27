/*
 * 暗号のサービスの RC4 の鍵 (advapi32 の CryptDeriveKey・CryptEncrypt・CryptDecrypt・CryptGetKeyParam・CryptDestroyKey)。
 * ハッシュから作った鍵の長さ・塩・出力と、拒まれる呼び方の答えと最後のエラー (前に 1234 にする) を書く。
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

#define MARK 1234u
#define PROV_RSA_FULL 1u
#define CRYPT_VERIFYCONTEXT 0xF0000000u
#define CALG_MD5 0x8003u
#define CALG_SHA1 0x8004u
#define CALG_RC4 0x6801u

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

static void fill(unsigned char *data) {
    DWORD i;
    for (i = 0; i < 40; i++) {
        data[i] = (unsigned char)(i * 5 + 1);
    }
}

static HCRYPT hashed(HCRYPT prov, DWORD alg) {
    HCRYPT hash = 0;
    CryptCreateHash(prov, alg, 0, 0, &hash);
    CryptHashData(hash, (const unsigned char *)"password", 8, 0);
    return hash;
}

static HCRYPT derive(const char *name, HCRYPT prov, DWORD alg, HCRYPT hash, DWORD flags) {
    HCRYPT key = 0xEEEEEEEEu;
    SetLastError(MARK);
    answer(name, CryptDeriveKey(prov, alg, hash, flags, &key));
    put(" key=");
    put_hex(key == 0 ? 0u : (key == 0xEEEEEEEEu ? 2u : 1u));
    put("\r\n");
    return key;
}

static void param(const char *name, HCRYPT key, DWORD which, DWORD room, int null, DWORD flags) {
    unsigned char data[24];
    DWORD size = room;
    DWORD i;
    for (i = 0; i < 24; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    answer(name, CryptGetKeyParam(key, which, null ? NULL : data, &size, flags));
    put(" size=");
    put_hex(size);
    bytes(data, 20);
    put("\r\n");
}

static void encrypt(const char *name, HCRYPT key, HCRYPT hash, BOOL final, DWORD flags, int null, DWORD length, DWORD room) {
    unsigned char data[40];
    DWORD size = length;
    fill(data);
    SetLastError(MARK);
    answer(name, CryptEncrypt(key, hash, final, flags, null ? NULL : data, &size, room));
    put(" size=");
    put_hex(size);
    bytes(data, 40);
    put("\r\n");
}

static void decrypt(const char *name, HCRYPT key, HCRYPT hash, BOOL final, DWORD flags, DWORD length) {
    unsigned char data[40];
    DWORD size = length;
    fill(data);
    SetLastError(MARK);
    answer(name, CryptDecrypt(key, hash, final, flags, data, &size));
    put(" size=");
    put_hex(size);
    bytes(data, 40);
    put("\r\n");
}

static void digest(const char *name, HCRYPT hash) {
    unsigned char data[20];
    DWORD size = 20;
    SetLastError(MARK);
    answer(name, CryptGetHashParam(hash, 2, data, &size, 0));
    bytes(data, size);
    put("\r\n");
}

static void destroy(const char *name, HCRYPT key) {
    SetLastError(MARK);
    shown(name, CryptDestroyKey(key));
}

static void lengths(HCRYPT prov, DWORD alg, const char *name, DWORD flags) {
    HCRYPT hash = hashed(prov, alg);
    HCRYPT key = derive(name, prov, CALG_RC4, hash, flags);
    if (key != 0 && key != 0xEEEEEEEEu) {
        param("  algid", key, 7, 24, 0, 0);
        param("  keylen", key, 9, 24, 0, 0);
        param("  blocklen", key, 8, 24, 0, 0);
        param("  salt", key, 2, 24, 0, 0);
        param("  permissions", key, 6, 24, 0, 0);
        encrypt("  encrypt", key, 0, 1, 0, 0, 32, 40);
        CryptDestroyKey(key);
    }
    CryptDestroyHash(hash);
}

void entry(void) {
    HCRYPT prov = 0;
    HCRYPT hash;
    HCRYPT other;
    HCRYPT key;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptrc4: start\r\n");
    CryptAcquireContextW(&prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT);
    lengths(prov, CALG_MD5, "md5.default", 0);
    lengths(prov, CALG_SHA1, "sha1.default", 0);
    lengths(prov, CALG_MD5, "md5.40", 40u << 16);
    lengths(prov, CALG_MD5, "md5.40.nosalt", 40u << 16 | 0x10);
    lengths(prov, CALG_MD5, "md5.40.createsalt", 40u << 16 | 4);
    lengths(prov, CALG_MD5, "md5.56", 56u << 16);
    lengths(prov, CALG_MD5, "md5.64.nosalt", 64u << 16 | 0x10);
    lengths(prov, CALG_MD5, "md5.128.nosalt", 128u << 16 | 0x10);
    lengths(prov, CALG_MD5, "md5.128.exportable", 128u << 16 | 1);
    lengths(prov, CALG_MD5, "md5.8", 8u << 16);
    lengths(prov, CALG_MD5, "md5.32", 32u << 16);
    lengths(prov, CALG_MD5, "md5.41", 41u << 16);
    lengths(prov, CALG_MD5, "md5.136", 136u << 16);
    lengths(prov, CALG_SHA1, "sha1.160", 160u << 16);
    lengths(prov, CALG_MD5, "md5.flags.unknown", 0x100);
    lengths(prov, CALG_MD5, "md5.flags.userprotected", 2);

    hash = hashed(prov, CALG_MD5);
    derive("derive.noalg", prov, 0, hash, 0);
    derive("derive.hashalg", prov, CALG_MD5, hash, 0);
    derive("derive.noprov", 0, CALG_RC4, hash, 0);
    derive("derive.nohash", prov, CALG_RC4, 0, 0);
    SetLastError(MARK);
    shown("derive.noout", CryptDeriveKey(prov, CALG_RC4, hash, 0, NULL));
    key = derive("derive.first", prov, CALG_RC4, hash, 0);
    SetLastError(MARK);
    shown("data.after", CryptHashData(hash, (const unsigned char *)"x", 1, 0));
    digest("hashval.after", hash);
    other = derive("derive.twice", prov, CALG_RC4, hash, 0);

    encrypt("stream.one", key, 0, 0, 0, 0, 16, 40);
    encrypt("stream.two", key, 0, 0, 0, 0, 16, 40);
    encrypt("stream.final", key, 0, 1, 0, 0, 16, 40);
    encrypt("stream.reset", key, 0, 1, 0, 0, 16, 40);
    decrypt("decrypt.one", key, 0, 0, 0, 16);
    decrypt("decrypt.two", key, 0, 1, 0, 16);
    decrypt("decrypt.zero", key, 0, 1, 0, 0);
    encrypt("zero", key, 0, 0, 0, 0, 0, 40);
    encrypt("zero.room0", key, 0, 0, 0, 0, 0, 0);
    encrypt("null.size", key, 0, 1, 0, 1, 16, 0);
    encrypt("null.room", key, 0, 1, 0, 1, 16, 40);
    encrypt("short", key, 0, 0, 0, 0, 16, 15);
    encrypt("after.short", key, 0, 1, 0, 0, 16, 16);
    encrypt("flags", key, 0, 1, 0x1234, 0, 16, 40);
    encrypt("flags.oaep", key, 0, 1, 0x40, 0, 16, 40);
    decrypt("decrypt.flags", key, 0, 1, 0x1234, 16);
    encrypt("nokey", 0, 0, 1, 0, 0, 16, 40);
    decrypt("decrypt.nokey", 0, 0, 1, 0, 16);

    param("algid.null", key, 7, 0, 1, 0);
    param("keylen.3", key, 9, 3, 0, 0);
    param("unknown", key, 0x1000, 24, 0, 0);
    param("param.flags", key, 7, 24, 0, 1);
    param("param.nokey", 0, 7, 24, 0, 0);
    SetLastError(MARK);
    shown("param.nosize", CryptGetKeyParam(key, 7, NULL, NULL, 0));

    /* データと一緒に取るハッシュは平文を足す。 */
    {
        HCRYPT sum = 0;
        CryptCreateHash(prov, CALG_MD5, 0, 0, &sum);
        encrypt("hashed.encrypt", key, sum, 1, 0, 0, 16, 40);
        digest("hashed.encrypt.sum", sum);
        encrypt("hashed.encrypt.finished", key, sum, 1, 0, 0, 16, 40);
        CryptDestroyHash(sum);
        sum = 0;
        CryptCreateHash(prov, CALG_MD5, 0, 0, &sum);
        decrypt("hashed.decrypt", key, sum, 1, 0, 16);
        digest("hashed.decrypt.sum", sum);
        decrypt("hashed.decrypt.finished", key, sum, 1, 0, 16);
        CryptDestroyHash(sum);
    }

    /* 列を進めた後の呼び方が列を戻すか。次の stream.* が e9fe なら戻った。 */
    encrypt("reset.base", key, 0, 1, 0, 0, 16, 40);
    encrypt("reset.advance", key, 0, 0, 0, 0, 16, 40);
    encrypt("reset.null.final", key, 0, 1, 0, 1, 16, 0);
    encrypt("reset.after.null", key, 0, 1, 0, 0, 16, 40);
    encrypt("reset.advance2", key, 0, 0, 0, 0, 16, 40);
    encrypt("reset.zero.final", key, 0, 1, 0, 0, 0, 40);
    encrypt("reset.after.zero", key, 0, 1, 0, 0, 16, 40);
    encrypt("reset.advance3", key, 0, 0, 0, 0, 16, 40);
    encrypt("reset.short.final", key, 0, 1, 0, 0, 16, 1);
    encrypt("reset.after.short", key, 0, 1, 0, 0, 16, 40);
    encrypt("reset.advance4", key, 0, 0, 0, 0, 16, 40);
    decrypt("reset.zero.decrypt", key, 0, 1, 0, 0);
    encrypt("reset.after.zero.decrypt", key, 0, 1, 0, 0, 16, 40);
    decrypt("zero.decrypt.more", key, 0, 0, 0, 0);
    {
        HCRYPT sum = 0;
        CryptCreateHash(prov, CALG_MD5, 0, 0, &sum);
        encrypt("hashed.short", key, sum, 0, 0, 0, 16, 8);
        digest("hashed.short.sum", sum);
        CryptHashData(sum, (const unsigned char *)"a", 1, 0);
        encrypt("reset.advance5", key, 0, 0, 0, 0, 16, 40);
        encrypt("finished.encrypt", key, sum, 1, 0, 0, 16, 40);
        encrypt("finished.encrypt.next", key, 0, 1, 0, 0, 16, 40);
        encrypt("reset.advance6", key, 0, 0, 0, 0, 16, 40);
        decrypt("finished.decrypt", key, sum, 1, 0, 16);
        encrypt("finished.decrypt.next", key, 0, 1, 0, 0, 16, 40);
        CryptDestroyHash(sum);
    }
    lengths(prov, CALG_MD5, "salt.128.create", 128u << 16 | 4);
    lengths(prov, CALG_MD5, "salt.56.create", 56u << 16 | 4);
    lengths(prov, CALG_MD5, "salt.40.both", 40u << 16 | 0x14);
    lengths(prov, CALG_SHA1, "salt.40.sha1.create", 40u << 16 | 4);
    {
        HCRYPT salted = 0;
        CryptDeriveKey(prov, CALG_RC4, hashed(prov, CALG_MD5), 40u << 16, &salted);
        param("salt.room10", salted, 2, 10, 0, 0);
        param("salt.null", salted, 2, 0, 1, 0);
        CryptDestroyKey(salted);
    }
    destroy("destroy", key);
    destroy("destroy.other", other);
    destroy("destroy.nokey", 0);
    CryptDestroyHash(hash);
    put("cryptrc4: end\r\n");
    ExitProcess(42);
}
